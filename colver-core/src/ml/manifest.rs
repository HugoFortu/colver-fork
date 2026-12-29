//! Manifeste d'un fichier de poids (ML-02) : ce que le modèle est, pour quelles règles, et
//! de quoi vérifier qu'on charge bien ce fichier-là.
//!
//! Un fichier texte à côté des poids, `<poids>.manifest`, au format de `Ruleset::canonical` :
//! un en-tête, puis une ligne `clé=valeur` par élément, sans dépendance.
//!
//! ```text
//! colver-weights-manifest
//! schema=1
//! model=dmc_play
//! architecture=dmc_mlp
//! hidden=1024
//! obs_schema=play_v2
//! obs_dim=532
//! action_schema=play_cards_32
//! profiles=house_coinche,house_classic
//! weights_bytes=10813568
//! weights_fnv1a64=1f0e…
//! engine_commit=00fc50a…
//! license=MIT
//! metric.arena_vs_p0=+3.2 [1.1 ; 5.3]
//! note.trained=3 nuits, 2026-12-30 → 2027-01-02
//! ```
//!
//! Les clés `metric.*` et `note.*` sont libres ; toute autre clé inconnue est refusée, comme
//! une clé obligatoire absente. L'empreinte FNV-1a 64 bits détecte un mauvais fichier ou un
//! fichier abîmé ; ce n'est pas une signature.

use std::fmt;

use super::schema::{self, ActionSchema, ObsSchema};
use crate::ruleset::Profile;

pub const HEADER: &str = "colver-weights-manifest";
pub const SCHEMA: u32 = 1;
/// Suffixe du manifeste, ajouté au chemin des poids.
pub const SUFFIX: &str = ".manifest";

/// Architectures que le moteur sait exécuter depuis un manifeste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Architecture {
    /// `dmc_net.rs`, variante standard : trois couches cachées (LayerNorm + ReLU), sortie linéaire.
    DmcMlp,
}

impl Architecture {
    pub const fn name(self) -> &'static str {
        match self {
            Architecture::DmcMlp => "dmc_mlp",
        }
    }

    fn from_name(s: &str) -> Option<Architecture> {
        (s == "dmc_mlp").then_some(Architecture::DmcMlp)
    }

    /// Nombre de flottants des poids.
    pub fn floats(self, obs_dim: usize, hidden: usize, outputs: usize) -> usize {
        match self {
            Architecture::DmcMlp => {
                (obs_dim + 2 * hidden) * hidden + 9 * hidden + hidden * outputs + outputs
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Rôle du modèle, par exemple `dmc_play`.
    pub model: String,
    pub architecture: Architecture,
    pub hidden: usize,
    pub obs: ObsSchema,
    pub actions: ActionSchema,
    /// Profils sur lesquels le modèle a été entraîné et évalué.
    pub profiles: Vec<Profile>,
    pub weights_bytes: u64,
    pub weights_fnv1a64: u64,
    pub engine_commit: String,
    pub license: String,
    /// `metric.*` et `note.*`, dans l'ordre du fichier.
    pub extra: Vec<(String, String)>,
}

/// Manifeste illisible, incohérent, ou qui ne correspond pas aux poids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    Format(String),
    MissingKey(&'static str),
    UnknownKey(String),
    Value { key: &'static str, value: String },
    /// `obs_dim` ne correspond pas à la taille du schéma nommé.
    ObsDim { schema: &'static str, expected: usize, found: usize },
    Size { expected: u64, found: u64 },
    Hash { expected: u64, found: u64 },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Format(s) => write!(f, "manifeste illisible : {s}"),
            ManifestError::MissingKey(k) => write!(f, "manifeste : clé « {k} » absente"),
            ManifestError::UnknownKey(k) => write!(f, "manifeste : clé « {k} » inconnue"),
            ManifestError::Value { key, value } => write!(f, "manifeste : {key} = « {value} » refusé"),
            ManifestError::ObsDim { schema, expected, found } => {
                write!(f, "manifeste : {schema} a {expected} nombres, obs_dim en annonce {found}")
            }
            ManifestError::Size { expected, found } => {
                write!(f, "poids : {found} octets, le manifeste en annonce {expected}")
            }
            ManifestError::Hash { expected, found } => {
                write!(f, "poids : empreinte {found:016x}, le manifeste annonce {expected:016x}")
            }
        }
    }
}

impl std::error::Error for ManifestError {}

/// FNV-1a 64 bits, la même que l'empreinte des règles.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

impl Manifest {
    /// Manifeste de poids qu'on vient d'écrire.
    #[allow(clippy::too_many_arguments)]
    pub fn describe(
        model: &str,
        architecture: Architecture,
        hidden: usize,
        obs: ObsSchema,
        actions: ActionSchema,
        profiles: Vec<Profile>,
        weights: &[u8],
        engine_commit: &str,
        license: &str,
    ) -> Manifest {
        Manifest {
            model: model.into(),
            architecture,
            hidden,
            obs,
            actions,
            profiles,
            weights_bytes: weights.len() as u64,
            weights_fnv1a64: fnv1a64(weights),
            engine_commit: engine_commit.into(),
            license: license.into(),
            extra: Vec::new(),
        }
    }

    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let mut lines = text.lines().map(str::trim_end).filter(|l| !l.is_empty());
        if lines.next() != Some(HEADER) {
            return Err(ManifestError::Format(format!("en-tête « {HEADER} » attendu")));
        }
        let mut values: Vec<(&str, &str)> = Vec::new();
        let mut extra = Vec::new();
        for line in lines {
            let (key, value) = line.split_once('=').ok_or_else(|| ManifestError::Format(line.into()))?;
            if key.starts_with("metric.") || key.starts_with("note.") {
                extra.push((key.to_string(), value.to_string()));
            } else if KEYS.contains(&key) {
                if values.iter().any(|(k, _)| *k == key) {
                    return Err(ManifestError::Format(format!("clé « {key} » répétée")));
                }
                values.push((key, value));
            } else {
                return Err(ManifestError::UnknownKey(key.into()));
            }
        }
        let get = |key: &'static str| {
            values.iter().find(|(k, _)| *k == key).map(|(_, v)| *v).ok_or(ManifestError::MissingKey(key))
        };
        let bad = |key: &'static str, value: &str| ManifestError::Value { key, value: value.into() };
        let number = |key: &'static str| -> Result<u64, ManifestError> {
            let v = get(key)?;
            v.parse().map_err(|_| bad(key, v))
        };

        let version = number("schema")?;
        if version != u64::from(SCHEMA) {
            return Err(bad("schema", get("schema")?));
        }
        let architecture = Architecture::from_name(get("architecture")?).ok_or_else(|| bad("architecture", get("architecture").unwrap()))?;
        let obs_name = get("obs_schema")?;
        let obs = schema::obs_schema(obs_name).ok_or_else(|| bad("obs_schema", obs_name))?;
        let obs_dim = number("obs_dim")? as usize;
        if obs_dim != obs.dim {
            return Err(ManifestError::ObsDim { schema: obs.name, expected: obs.dim, found: obs_dim });
        }
        let action_name = get("action_schema")?;
        let actions = schema::action_schema(action_name).ok_or_else(|| bad("action_schema", action_name))?;
        let profiles_text = get("profiles")?;
        let profiles = profiles_text
            .split(',')
            .map(|p| Profile::from_name(p.trim()))
            .collect::<Option<Vec<_>>>()
            .filter(|p| !p.is_empty())
            .ok_or_else(|| bad("profiles", profiles_text))?;
        let hash_text = get("weights_fnv1a64")?;
        let weights_fnv1a64 = u64::from_str_radix(hash_text, 16).map_err(|_| bad("weights_fnv1a64", hash_text))?;
        let hidden = number("hidden")? as usize;
        if hidden == 0 {
            return Err(bad("hidden", "0"));
        }
        let model = get("model")?;
        if model.is_empty() {
            return Err(bad("model", model));
        }
        Ok(Manifest {
            model: model.into(),
            architecture,
            hidden,
            obs,
            actions,
            profiles,
            weights_bytes: number("weights_bytes")?,
            weights_fnv1a64,
            engine_commit: get("engine_commit")?.into(),
            license: get("license")?.into(),
            extra,
        })
    }

    /// Le texte du manifeste, dans l'ordre canonique des clés.
    pub fn format(&self) -> String {
        let profiles: Vec<&str> = self.profiles.iter().map(|p| p.name()).collect();
        let mut out = format!(
            "{HEADER}\nschema={SCHEMA}\nmodel={}\narchitecture={}\nhidden={}\nobs_schema={}\nobs_dim={}\n\
             action_schema={}\nprofiles={}\nweights_bytes={}\nweights_fnv1a64={:016x}\nengine_commit={}\nlicense={}\n",
            self.model,
            self.architecture.name(),
            self.hidden,
            self.obs.name,
            self.obs.dim,
            self.actions.name,
            profiles.join(","),
            self.weights_bytes,
            self.weights_fnv1a64,
            self.engine_commit,
            self.license
        );
        for (key, value) in &self.extra {
            out.push_str(&format!("{key}={value}\n"));
        }
        out
    }

    /// Les poids sont-ils ceux du manifeste (taille, empreinte, nombre de flottants de
    /// l'architecture) ?
    pub fn verify(&self, weights: &[u8]) -> Result<(), ManifestError> {
        let found = weights.len() as u64;
        if found != self.weights_bytes {
            return Err(ManifestError::Size { expected: self.weights_bytes, found });
        }
        let floats = self.architecture.floats(self.obs.dim, self.hidden, self.actions.size) as u64;
        if 4 * floats != self.weights_bytes {
            return Err(ManifestError::Size { expected: 4 * floats, found });
        }
        let hash = fnv1a64(weights);
        if hash != self.weights_fnv1a64 {
            return Err(ManifestError::Hash { expected: self.weights_fnv1a64, found: hash });
        }
        Ok(())
    }

    pub fn covers(&self, profile: Profile) -> bool {
        self.profiles.contains(&profile)
    }
}

const KEYS: [&str; 12] = [
    "schema",
    "model",
    "architecture",
    "hidden",
    "obs_schema",
    "obs_dim",
    "action_schema",
    "profiles",
    "weights_bytes",
    "weights_fnv1a64",
    "engine_commit",
    "license",
];

/// Chemin du manifeste des poids `weights`.
pub fn path_for(weights: &str) -> String {
    format!("{weights}{SUFFIX}")
}

/// Lit le manifeste de `weights` s'il existe. `Ok(None)` : pas de manifeste (ancien format).
pub fn read_for(weights: &str) -> Result<Option<Manifest>, ManifestError> {
    match std::fs::read_to_string(path_for(weights)) {
        Ok(text) => Manifest::parse(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ManifestError::Format(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ml::schema::{PLAY_CARDS, PLAY_OBS_V2};

    fn weights(hidden: usize) -> Vec<u8> {
        let n = Architecture::DmcMlp.floats(PLAY_OBS_V2.dim, hidden, 32);
        (0..n).flat_map(|i| (i as f32 * 1e-3).to_le_bytes()).collect()
    }

    fn sample(w: &[u8]) -> Manifest {
        let mut m = Manifest::describe(
            "dmc_play",
            Architecture::DmcMlp,
            16,
            PLAY_OBS_V2,
            PLAY_CARDS,
            vec![Profile::HouseCoinche, Profile::HouseClassic],
            w,
            "00fc50a",
            "MIT",
        );
        m.extra.push(("metric.arena_vs_p0".into(), "+3.2 [1.1 ; 5.3]".into()));
        m
    }

    #[test]
    fn a_manifest_round_trips_and_verifies_its_weights() {
        let w = weights(16);
        let m = sample(&w);
        let text = m.format();
        assert!(text.starts_with("colver-weights-manifest\nschema=1\nmodel=dmc_play\n"));
        assert!(text.contains("profiles=house_coinche,house_classic\n"));
        assert_eq!(Manifest::parse(&text), Ok(m.clone()));
        assert_eq!(m.verify(&w), Ok(()));
        assert!(m.covers(Profile::HouseClassic) && !m.covers(Profile::HouseContree));
        // La FNV-1a de référence (vecteurs publiés).
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    }

    #[test]
    fn wrong_weights_are_refused() {
        let w = weights(16);
        let m = sample(&w);
        let mut flipped = w.clone();
        flipped[100] ^= 1;
        assert!(matches!(m.verify(&flipped), Err(ManifestError::Hash { .. })));
        assert!(matches!(m.verify(&w[..w.len() - 4]), Err(ManifestError::Size { .. })));
        // Un manifeste honnête pour une autre taille cachée ne passe pas non plus.
        let other = weights(8);
        let lying = Manifest { hidden: 16, ..sample(&other) };
        assert!(matches!(lying.verify(&other), Err(ManifestError::Size { .. })));
    }

    #[test]
    fn malformed_manifests_are_refused() {
        let text = sample(&weights(16)).format();
        let cases: Vec<(String, &str)> = vec![
            (text.replacen("colver-weights-manifest", "colver-weights", 1), "en-tête"),
            (text.replace("schema=1\n", "schema=2\n"), "version"),
            (text.replace("obs_dim=532", "obs_dim=415"), "obs_dim"),
            (text.replace("obs_schema=play_v2", "obs_schema=play_v1"), "schéma inconnu"),
            (text.replace("action_schema=play_cards_32", "action_schema=cards"), "actions inconnues"),
            (text.replace("profiles=house_coinche,house_classic", "profiles=house_coinche,belote"), "profil inconnu"),
            (text.replace("profiles=house_coinche,house_classic", "profiles="), "aucun profil"),
            (text.replace("architecture=dmc_mlp", "architecture=transformer"), "architecture"),
            (text.replace("license=MIT\n", ""), "clé absente"),
            (format!("{text}seed=1\n"), "clé inconnue"),
            (format!("{text}license=GPL\n"), "clé répétée"),
            (format!("{text}sans signe égal\n"), "ligne illisible"),
        ];
        for (bad, why) in cases {
            assert!(Manifest::parse(&bad).is_err(), "{why}");
        }
    }
}
