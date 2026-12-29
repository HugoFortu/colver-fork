//! Liaison Python du contrat de session (`colver-session`, ticket SES-06).
//!
//! Adaptateur mince : aucune règle ici. Les objets passent la frontière sous la
//! forme exacte du schéma JSON v1 (`colver-session/schema/v1/`) — `dict`, `list`,
//! `str`, `int` —, convertis par `serde_json` et le module `json` de Python. Le
//! backend reçoit donc ce qu'il enverrait au client, sans table de conversion à lui.
//!
//! Erreurs :
//! - refus du contrat → `SessionError`, avec `code` (code stable) et `message` ;
//! - action ou opération mal formée → `SessionError` `INVALID_ACTION` (elle vient
//!   d'un client) ; snapshot mal formé → `INVALID_SNAPSHOT` ;
//! - siège inconnu → `ValueError` (c'est l'hôte qui choisit les sièges).
//!
//! `Bot.decide` libère le GIL pendant le calcul : plusieurs tables peuvent faire
//! réfléchir leurs bots en parallèle depuis des fils Python.

use std::time::Duration;

use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use serde::de::DeserializeOwned;
use serde::Serialize;

use colver_session as session;
use colver_session::{DecisionSource, ErrorCode, FallbackReason, Seat};

// pyo3 0.22 : la macro teste une feature `gil-refs` inconnue de cette crate
// (avertissement `unexpected_cfgs` sans portée réelle), d'où le module dédié.
#[allow(unexpected_cfgs)]
mod exception {
    use super::*;
    create_exception!(
        colver.session,
        SessionError,
        PyException,
        "Refus du contrat de session. `code` : code stable (NOT_YOUR_TURN, INVALID_ACTION…), `message` : texte sans information privée."
    );
}
use exception::SessionError;

fn session_err(py: Python<'_>, e: session::SessionError) -> PyErr {
    let err = SessionError::new_err(format!("{}: {}", e.code.as_str(), e.message));
    let value = err.value_bound(py);
    // Un attribut sur une instance d'exception ne peut pas échouer en pratique ;
    // si c'était le cas, l'erreur partirait quand même, sans ses attributs.
    let _ = value.setattr("code", e.code.as_str());
    let _ = value.setattr("message", e.message);
    err
}

fn code_err(py: Python<'_>, code: ErrorCode) -> PyErr {
    session_err(py, code.into())
}

/// Valeur Rust → objet Python, au format du schéma JSON.
fn to_py<T: Serialize>(py: Python<'_>, value: &T) -> PyResult<PyObject> {
    let text = serde_json::to_string(value)
        .map_err(|e| PyValueError::new_err(format!("sérialisation impossible : {e}")))?;
    Ok(py.import_bound("json")?.call_method1("loads", (text,))?.unbind())
}

/// Objet Python → valeur Rust ; un objet qui ne respecte pas le schéma est refusé avec `code`.
fn from_py<T: DeserializeOwned>(py: Python<'_>, obj: &Bound<'_, PyAny>, code: ErrorCode) -> PyResult<T> {
    let text: String = py
        .import_bound("json")?
        .call_method1("dumps", (obj,))
        .map_err(|_| code_err(py, code))?
        .extract()?;
    // Message fixé par le code (schéma, « Erreurs ») : pas de détail serde, qui
    // recopierait l'entrée du client.
    serde_json::from_str(&text).map_err(|_| code_err(py, code))
}

fn parse_seat(name: &str) -> PyResult<Seat> {
    serde_json::from_value(serde_json::Value::String(name.to_string())).map_err(|_| {
        PyValueError::new_err(format!(
            "siège inconnu : {name:?} (attendu : north, east, south, west)"
        ))
    })
}

fn seat_str(py: Python<'_>, s: Seat) -> PyResult<PyObject> {
    to_py(py, &s)
}

/// Résultat d'une opération acceptée : nouvelle révision et événements.
///
/// `events` contient tout, avec l'audience de chaque événement : c'est la vue de
/// confiance du serveur. Pour un client, `events_for(seat)` ou `public_events()`.
#[pyclass(module = "colver.session", name = "Transition", frozen)]
pub struct PyTransition {
    inner: session::Transition,
}

#[pymethods]
impl PyTransition {
    #[getter]
    fn revision(&self) -> u64 {
        self.inner.revision
    }

    /// Tous les événements, avec leur audience (`{"audience": ..., "event": ...}`).
    #[getter]
    fn events(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner.events)
    }

    /// Événements à remettre à un siège : publics et privés qui lui sont destinés.
    fn events_for(&self, py: Python<'_>, seat: &str) -> PyResult<PyObject> {
        to_py(py, &self.inner.events_for(parse_seat(seat)?))
    }

    /// Événements publics seulement (spectateurs, journal public).
    fn public_events(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner.public_events())
    }

    /// La transition complète au format du schéma (`{"revision", "events"}`).
    fn to_dict(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner)
    }

    fn __repr__(&self) -> String {
        format!(
            "Transition(revision={}, events={})",
            self.inner.revision,
            self.inner.events.len()
        )
    }
}

fn transition(py: Python<'_>, t: Result<session::Transition, session::SessionError>) -> PyResult<PyTransition> {
    t.map(|inner| PyTransition { inner }).map_err(|e| session_err(py, e))
}

/// Un match validé. Toute action est vérifiée (fin de match, révision, phase,
/// siège, légalité) avant de toucher l'état ; un refus ne change rien.
///
/// L'objet contient la graine et les mains : il reste côté serveur.
#[pyclass(module = "colver.session", name = "Match")]
pub struct PyMatch {
    inner: session::Match,
}

#[pymethods]
impl PyMatch {
    /// Crée un match et distribue la première donne. Renvoie `(match, transition)`.
    #[staticmethod]
    fn create(py: Python<'_>, ruleset: &str, seed: u64) -> PyResult<(PyMatch, PyTransition)> {
        let (inner, t) = session::Match::create(ruleset, seed).map_err(|e| session_err(py, e))?;
        Ok((PyMatch { inner }, PyTransition { inner: t }))
    }

    /// Rejoue un journal d'opérations depuis la graine.
    #[staticmethod]
    fn replay(py: Python<'_>, ruleset: &str, seed: u64, journal: &Bound<'_, PyAny>) -> PyResult<PyMatch> {
        let ops: Vec<session::Operation> = from_py(py, journal, ErrorCode::InvalidAction)?;
        session::Match::replay(ruleset, seed, &ops)
            .map(|inner| PyMatch { inner })
            .map_err(|e| session_err(py, e))
    }

    /// Reprend un match depuis un snapshot de confiance (`dict`, voir `snapshot()`).
    #[staticmethod]
    fn restore(py: Python<'_>, snapshot: &Bound<'_, PyAny>) -> PyResult<PyMatch> {
        let snap: session::TrustedSnapshot = from_py(py, snapshot, ErrorCode::InvalidSnapshot)?;
        session::Match::restore(&snap)
            .map(|inner| PyMatch { inner })
            .map_err(|e| session_err(py, e))
    }

    /// Snapshot de confiance (contient les mains et l'état du RNG) : jamais à un client.
    fn snapshot(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner.snapshot())
    }

    #[getter]
    fn revision(&self) -> u64 {
        self.inner.revision()
    }

    #[getter]
    fn phase(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner.phase())
    }

    /// Siège qui doit agir, ou `None` (fin de donne, fin de match).
    #[getter]
    fn current_player(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner.current_player())
    }

    #[getter]
    fn dealer(&self, py: Python<'_>) -> PyResult<PyObject> {
        seat_str(py, self.inner.dealer())
    }

    #[getter]
    fn deal_number(&self) -> u32 {
        self.inner.deal_number()
    }

    /// Scores cumulés du match : `{"ns": int, "ew": int}`.
    #[getter]
    fn scores(&self, py: Python<'_>) -> PyResult<PyObject> {
        let d = PyDict::new_bound(py);
        for team in [session::Team::Ns, session::Team::Ew] {
            d.set_item(to_py(py, &team)?, self.inner.score(team))?;
        }
        Ok(d.into_any().unbind())
    }

    /// Résultats des donnes terminées.
    #[getter]
    fn deal_results(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner.deal_results())
    }

    /// Équipe gagnante (`"ns"`, `"ew"`), ou `None` tant que le match continue.
    #[getter]
    fn winner(&self, py: Python<'_>) -> PyResult<PyObject> {
        to_py(py, &self.inner.winner())
    }

    fn hand(&self, py: Python<'_>, seat: &str) -> PyResult<PyObject> {
        to_py(py, &self.inner.hand(parse_seat(seat)?))
    }

    fn legal_actions(&self, py: Python<'_>, seat: &str) -> PyResult<PyObject> {
        to_py(py, &self.inner.legal_actions(parse_seat(seat)?))
    }

    /// Vue filtrée d'un siège : ce que ce joueur a le droit de savoir, rien d'autre.
    fn observe(&self, py: Python<'_>, seat: &str) -> PyResult<PyObject> {
        to_py(py, &self.inner.observe(parse_seat(seat)?))
    }

    fn apply_action(
        &mut self,
        py: Python<'_>,
        seat: &str,
        action: &Bound<'_, PyAny>,
        expected_revision: u64,
    ) -> PyResult<PyTransition> {
        let s = parse_seat(seat)?;
        let action: session::Action = from_py(py, action, ErrorCode::InvalidAction)?;
        transition(py, self.inner.apply_action(s, action, expected_revision))
    }

    fn start_next_deal(&mut self, py: Python<'_>, expected_revision: u64) -> PyResult<PyTransition> {
        transition(py, self.inner.start_next_deal(expected_revision))
    }

    /// Applique une opération du journal (`{"op": "action", ...}` ou `{"op": "start_next_deal"}`).
    fn apply(&mut self, py: Python<'_>, op: &Bound<'_, PyAny>, expected_revision: u64) -> PyResult<PyTransition> {
        let op: session::Operation = from_py(py, op, ErrorCode::InvalidAction)?;
        transition(py, self.inner.apply(op, expected_revision))
    }

    fn __repr__(&self) -> String {
        format!(
            "Match(deal={}, revision={}, phase={:?})",
            self.inner.deal_number(),
            self.inner.revision(),
            self.inner.phase()
        )
    }
}

/// Un bot assis à un siège : position masquée (jamais les mains adverses),
/// échéance ferme, secours heuristique, jamais de réseau.
///
/// `spec` : spec TOML (format de `arena/bots/`) ; `None` → bot heuristique seul.
/// Une spec invalide, un modèle absent ou le sidecar HTTP ne lèvent pas d'erreur :
/// le bot joue sur son secours et `degraded` en donne la raison.
#[pyclass(module = "colver.session", name = "Bot")]
pub struct PyBot {
    inner: session::Bot,
}

fn reason_parts(r: &FallbackReason) -> (&'static str, Option<String>) {
    match r {
        FallbackReason::NoPrimary(why) => ("no_primary", Some(why.clone())),
        FallbackReason::Timeout => ("timeout", None),
        FallbackReason::Error(why) => ("error", Some(why.clone())),
        FallbackReason::Panic => ("panic", None),
        FallbackReason::IllegalAction => ("illegal_action", None),
    }
}

#[pymethods]
impl PyBot {
    #[new]
    #[pyo3(signature = (seat, spec=None, deadline_ms=1000))]
    fn new(seat: &str, spec: Option<&str>, deadline_ms: u64) -> PyResult<PyBot> {
        let s = parse_seat(seat)?;
        let inner = match spec {
            Some(toml) => session::Bot::from_toml(s, toml, Duration::from_millis(deadline_ms)),
            None => session::Bot::heuristic(s),
        };
        Ok(PyBot { inner })
    }

    #[getter]
    fn seat(&self, py: Python<'_>) -> PyResult<PyObject> {
        seat_str(py, self.inner.seat())
    }

    /// Raison pour laquelle le joueur principal manque, ou `None` s'il est là.
    #[getter]
    fn degraded(&self) -> Option<String> {
        self.inner.degraded().map(str::to_string)
    }

    /// Choisit une action légale pour le siège du bot, sans la jouer.
    ///
    /// Renvoie `{"action", "source", "reason", "detail", "elapsed_ms"}` ; `source`
    /// vaut `primary`, `forced`, `rule` (déclaration d'annonce, règle fixe),
    /// `fallback` ou `first_legal`, `reason` dit pourquoi le joueur principal n'a pas
    /// joué (`timeout`, `error`, `panic`, `illegal_action`, `no_primary`). Lève `SessionError` si ce n'est pas au bot
    /// de jouer. Le GIL est libéré pendant le calcul ; le match ne peut pas être
    /// modifié pendant ce temps (`RuntimeError` « already borrowed »).
    fn decide(&mut self, py: Python<'_>, m: PyRef<'_, PyMatch>) -> PyResult<PyObject> {
        let bot = &mut self.inner;
        let inner = &m.inner;
        let decision = py
            .allow_threads(move || bot.decide(inner))
            .map_err(|e| session_err(py, e))?;
        let (source, reason) = match &decision.source {
            DecisionSource::Forced => ("forced", None),
            DecisionSource::Primary => ("primary", None),
            DecisionSource::Rule => ("rule", None),
            DecisionSource::Fallback(r) => ("fallback", Some(reason_parts(r))),
            DecisionSource::FirstLegal(r) => ("first_legal", Some(reason_parts(r))),
        };
        let d = PyDict::new_bound(py);
        d.set_item("action", to_py(py, &decision.action)?)?;
        d.set_item("source", source)?;
        d.set_item("reason", reason.as_ref().map(|(k, _)| *k))?;
        d.set_item("detail", reason.and_then(|(_, why)| why))?;
        d.set_item("elapsed_ms", decision.elapsed.as_secs_f64() * 1000.0)?;
        Ok(d.into_any().unbind())
    }

    fn __repr__(&self) -> String {
        format!(
            "Bot(seat={:?}, degraded={:?})",
            self.inner.seat(),
            self.inner.degraded()
        )
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyMatch>()?;
    m.add_class::<PyBot>()?;
    m.add_class::<PyTransition>()?;
    m.add("SessionError", m.py().get_type_bound::<SessionError>())?;
    m.add("SESSION_SCHEMA_VERSION", session::SCHEMA_VERSION)?;
    m.add("SESSION_SNAPSHOT_VERSION", session::SNAPSHOT_VERSION)?;
    m.add(
        "SESSION_ERROR_CODES",
        ErrorCode::ALL.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
    )?;
    m.add("UPSTREAM_LEGACY", session::UPSTREAM_LEGACY)?;
    Ok(())
}
