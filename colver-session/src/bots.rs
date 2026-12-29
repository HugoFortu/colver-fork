//! Bots dans la session (feature `bots`).
//!
//! Un [`Bot`] occupe un siège et produit une action pour ce siège à partir du
//! [`Match`]. Il garantit trois choses :
//!
//! 1. **Information cachée.** Le joueur de `colver-core` ne reçoit jamais les
//!    vraies mains adverses : les cartes cachées pour son siège sont remplacées
//!    par une répartition canonique qui ne dépend que de l'information publique
//!    (tailles des mains, cartes jouées). Un bot qui lirait les mains adverses
//!    lirait des cartes sans rapport avec la partie.
//! 2. **Pas de blocage.** Le joueur principal décide dans un fil séparé, sous une
//!    échéance ferme. Au-delà, ou en cas d'erreur, de panique ou d'action
//!    illégale, le bot de secours heuristique répond ; s'il échoue lui aussi, la
//!    première action légale est jouée.
//! 3. **Jamais de réseau.** Une spec qui demande des mondes au sidecar HTTP est
//!    refusée : le bot démarre alors sur son seul secours, et le dit.
//!
//! Chaque joueur observe toutes les actions de la donne (règle de `docs/agents.md`).
//! Le bot les rattrape lui-même depuis le journal du match : l'hôte n'a rien à lui
//! transmettre, et un bot créé après une restauration se remet à jour seul.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use colver_core::agent::spec::WorldSourceKind;
use colver_core::agent::{AgentError, AgentSpec, MatchContext, Player};
use colver_core::bid_schema::BidMask;
use colver_core::state::GameState;

use crate::error::{ErrorCode, SessionError};
use crate::legacy::LegacyAction;
use crate::session::{Match, Stage};
use crate::types::{Action, Seat};

/// Spec du bot de secours : heuristiques d'enchères et de jeu, sans modèle ni réseau.
pub const FALLBACK_SPEC: &str = "[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"heuristic\"\n";

/// Pourquoi le bot n'a pas joué le coup de son joueur principal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FallbackReason {
    /// Pas de joueur principal (spec invalide, modèle absent, sidecar refusé…).
    NoPrimary(String),
    /// Échéance dépassée.
    Timeout,
    /// Le joueur principal a renvoyé une erreur.
    Error(String),
    /// Le joueur principal a paniqué.
    Panic,
    /// Le joueur principal a proposé une action illégale.
    IllegalAction,
}

/// Qui a choisi l'action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecisionSource {
    /// Une seule action légale : jouée sans consulter de joueur.
    Forced,
    /// Le joueur principal.
    Primary,
    /// Le bot de secours heuristique.
    Fallback(FallbackReason),
    /// Dernier recours : la première action légale.
    FirstLegal(FallbackReason),
    /// Règle fixe du moteur, sans consulter de joueur : la déclaration d'annonce, meilleure
    /// annonce ou « pas d'annonce » (`announce::default_declaration`), jusqu'à ce que les
    /// joueurs la décident eux-mêmes (ANN-05).
    Rule,
}

/// Décision d'un bot : une action légale pour son siège.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotDecision {
    pub action: Action,
    pub source: DecisionSource,
    pub elapsed: Duration,
}

/// Un joueur du moteur et ce qu'il a déjà observé de la donne en cours.
struct Tracked {
    player: Box<dyn Player>,
    ctx: MatchContext,
    /// Donne observée (numéro dans le match) et nombre d'actions déjà vues.
    deal: u32,
    seen: usize,
}

impl Tracked {
    fn new(player: Box<dyn Player>) -> Tracked {
        Tracked {
            player,
            ctx: MatchContext::new(0),
            deal: 0,
            seen: 0,
        }
    }

    /// Rattrape les actions de la donne en cours que le joueur n'a pas encore observées.
    fn sync(&mut self, m: &Match, viewer: Seat) {
        // Les règles du match : sous tes règles, enchères et jeu diffèrent d'upstream_legacy.
        // En classique, la donne commence par la prise (retourne et talon).
        let start = m.deal_start();
        if self.seen > m.deal_actions.len() {
            self.deal = 0;
        }
        let mut real = start;
        // Classique : le joueur commence la donne une fois la prise faite, sans en observer
        // les paroles (`game_loop::init_players`, CLA-03). Ailleurs, dès la donne.
        let mut first = 0;
        if real.phase == colver_core::state::Phase::Taking {
            while first < m.deal_actions.len() && real.phase == colver_core::state::Phase::Taking {
                let index = engine_index(&real, m.deal_actions[first].action);
                colver_core::bid_schema::step_v2(&mut real, index).expect("action du journal, déjà validée");
                first += 1;
            }
            if real.phase == colver_core::state::Phase::Taking {
                // Prise en cours : décidée par l'heuristique de prise, sans état du joueur.
                return;
            }
        }
        if self.deal != m.deal_number {
            self.player.init_deal(&masked(&real, viewer, None));
            self.ctx = MatchContext::new(m.state.dealer);
            self.deal = m.deal_number;
            self.seen = first;
        }
        for (k, record) in m.deal_actions.iter().enumerate().skip(first) {
            let index = engine_index(&real, record.action);
            // Les joueurs observent les enchères au schéma v2 (TRU-06) : TA, SA et générale
            // compris, comme ils décident. Pas encore les déclarations d'annonces, qu'ils ne
            // savent pas lire (ANN-05) : elles avancent seulement la position.
            if k >= self.seen && !record.action.is_declaration() {
                let forced = match record.action {
                    Action::PlayCard { card } => Some((record.seat, card.index())),
                    _ => None,
                };
                let before = masked(&real, viewer, forced);
                self.player.observe(&before, record.seat.index(), index);
                self.ctx.track(&before, index);
            }
            colver_core::bid_schema::step_v2(&mut real, index).expect("action du journal, déjà validée");
        }
        self.seen = m.deal_actions.len();
        self.ctx.scores = m.scores;
    }

    /// Décision du joueur sur la position masquée courante.
    fn decide(&mut self, m: &Match, seat: Seat) -> Result<u8, AgentError> {
        self.sync(m, seat);
        let state = masked(&m.state, seat, None);
        self.player.action(&state, &self.ctx)
    }
}

/// La position telle qu'un siège a le droit de la connaître : voir
/// [`colver_core::agent::masked_view`], dont c'est l'adaptation aux types de la session.
pub(crate) fn masked(state: &GameState, viewer: Seat, forced: Option<(Seat, u8)>) -> GameState {
    colver_core::agent::masked_view(state, viewer.index(), forced.map(|(s, c)| (s.index(), c)))
}

/// Indice moteur d'une action dans la position `state` : carte 0–31, déclaration
/// d'annonce 32–36, ou enchère au schéma v2 (0–68).
fn engine_index(state: &GameState, action: Action) -> u8 {
    if state.phase == colver_core::state::Phase::Taking {
        return crate::session::take_index(action).expect("prise du journal, déjà validée");
    }
    match action {
        Action::PlayCard { card } => card.index(),
        a if a.is_declaration() => crate::session::declaration_index(state, a).expect("déclaration du journal, déjà validée"),
        bid => bid.to_bid_index_v2().expect("toute enchère a un indice v2"),
    }
}

/// Un bot assis à un siège.
pub struct Bot {
    seat: Seat,
    deadline: Duration,
    spec: Option<AgentSpec>,
    primary: Option<Tracked>,
    /// Raison de l'absence du joueur principal, s'il manque.
    missing: Option<String>,
    /// Donne pendant laquelle le joueur principal a été perdu (échéance, panique) :
    /// il est reconstruit à la donne suivante si sa spec est connue.
    lost_in_deal: Option<u32>,
    fallback: Tracked,
}

impl Bot {
    /// Bot décrit par une spec TOML (format de `arena/bots/`). Ne échoue jamais :
    /// si la spec est invalide, demande le sidecar ou un modèle absent, le bot
    /// joue avec son seul secours et [`Bot::degraded`] en donne la raison.
    pub fn from_toml(seat: Seat, toml: &str, deadline: Duration) -> Bot {
        let mut bot = Bot::fallback_only(seat, deadline, String::new());
        bot.missing = None;
        match AgentSpec::from_toml_str(toml).and_then(|spec| {
            refuse_sidecar(&spec)?;
            Ok(spec)
        }) {
            Ok(spec) => {
                match spec.build(seat.index()) {
                    Ok(player) => bot.primary = Some(Tracked::new(player)),
                    Err(e) => bot.missing = Some(e.to_string()),
                }
                bot.spec = Some(spec);
            }
            Err(e) => bot.missing = Some(e.to_string()),
        }
        bot
    }

    /// Bot dont le joueur principal est fourni par l'hôte (stratégie maison, tests).
    pub fn with_player(seat: Seat, player: Box<dyn Player>, deadline: Duration) -> Bot {
        let mut bot = Bot::fallback_only(seat, deadline, String::new());
        bot.missing = None;
        bot.primary = Some(Tracked::new(player));
        bot
    }

    /// Bot de secours seul : heuristiques, sans modèle.
    pub fn heuristic(seat: Seat) -> Bot {
        Bot::fallback_only(seat, Duration::from_secs(1), "heuristic bot".into())
    }

    fn fallback_only(seat: Seat, deadline: Duration, reason: String) -> Bot {
        let fallback = AgentSpec::from_toml_str(FALLBACK_SPEC)
            .and_then(|spec| spec.build(seat.index()))
            .expect("la spec de secours est valide et sans modèle");
        Bot {
            seat,
            deadline,
            spec: None,
            primary: None,
            missing: Some(reason),
            lost_in_deal: None,
            fallback: Tracked::new(fallback),
        }
    }

    pub fn seat(&self) -> Seat {
        self.seat
    }

    /// Raison pour laquelle le joueur principal manque, ou `None` s'il est là.
    pub fn degraded(&self) -> Option<&str> {
        if self.primary.is_some() {
            None
        } else {
            Some(self.missing.as_deref().unwrap_or("primary player unavailable"))
        }
    }

    /// Choisit une action légale pour le siège du bot. Erreur seulement si ce
    /// n'est pas à lui de jouer (`NOT_YOUR_TURN`, `WRONG_PHASE`, `MATCH_OVER`).
    pub fn decide(&mut self, m: &Match) -> Result<BotDecision, SessionError> {
        let started = Instant::now();
        match m.stage {
            Stage::MatchOver(_) => return Err(ErrorCode::MatchOver.into()),
            Stage::DealOver => return Err(ErrorCode::WrongPhase.into()),
            Stage::InDeal => {}
        }
        if m.current_player() != Some(self.seat) {
            return Err(ErrorCode::NotYourTurn.into());
        }
        let legal = m.legal_actions(self.seat);
        let done = |action, source| BotDecision {
            action,
            source,
            elapsed: started.elapsed(),
        };
        if legal.len() == 1 {
            return Ok(done(legal[0], DecisionSource::Forced));
        }
        if m.state.awaiting_declaration() {
            let index = colver_core::announce::default_declaration(&m.state);
            let action = legal.iter().copied().find(|&a| crate::session::declaration_index(&m.state, a) == Some(index));
            return Ok(done(action.expect("déclaration tirée du masque"), DecisionSource::Rule));
        }
        let reason = match self.unfit_for(&m.state) {
            Some(why) => FallbackReason::NoPrimary(why),
            None => {
                self.rebuild_if_due(m);
                match self.ask_primary(m) {
                    Ok(action) if legal.contains(&action) => return Ok(done(action, DecisionSource::Primary)),
                    Ok(_) => FallbackReason::IllegalAction,
                    Err(reason) => reason,
                }
            }
        };
        match self.fallback.decide(m, self.seat).ok().and_then(|i| from_engine(m, i)) {
            Some(action) if legal.contains(&action) => Ok(done(action, DecisionSource::Fallback(reason))),
            _ => Ok(done(legal[0], DecisionSource::FirstLegal(reason))),
        }
    }

    /// Raison de ne pas consulter le joueur principal dans cette donne : ses règles vont
    /// au-delà du schéma d'enchères v1 (TA, SA ou générale), que sa spec ne sait pas lire
    /// (modèle ou mondes playgen entraînés sous `upstream_legacy`, voir
    /// [`AgentSpec::check_all_or_no_trump`]). Le secours heuristique joue à sa place, de
    /// l'enchère à la dernière carte. Un joueur fourni par l'hôte (`with_player`) est
    /// toujours consulté.
    fn unfit_for(&self, state: &GameState) -> Option<String> {
        let rules = state.ruleset.rules()?;
        if BidMask::for_rules(rules).to_v1().is_some() {
            return None;
        }
        let e = self.spec.as_ref()?.check_all_or_no_trump().err()?;
        Some(format!("this match's bids go beyond schema v1 (all-trump, no-trump or générale): {e}"))
    }

    /// Le joueur principal décide dans un fil séparé, sous échéance.
    fn ask_primary(&mut self, m: &Match) -> Result<Action, FallbackReason> {
        let Some(mut tracked) = self.primary.take() else {
            let why = self.missing.clone().unwrap_or_else(|| "primary player unavailable".into());
            return Err(FallbackReason::NoPrimary(why));
        };
        let (tx, rx) = mpsc::channel();
        let snapshot = m.clone();
        let seat = self.seat;
        thread::spawn(move || {
            let result = tracked.decide(&snapshot, seat);
            let _ = tx.send((tracked, result));
        });
        match rx.recv_timeout(self.deadline) {
            Ok((tracked, result)) => {
                self.primary = Some(tracked);
                match result {
                    Ok(index) => from_engine(m, index).ok_or(FallbackReason::IllegalAction),
                    Err(e) => Err(FallbackReason::Error(e.to_string())),
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.lose_primary(m, "primary player exceeded its deadline");
                Err(FallbackReason::Timeout)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.lose_primary(m, "primary player panicked");
                Err(FallbackReason::Panic)
            }
        }
    }

    fn lose_primary(&mut self, m: &Match, why: &str) {
        self.missing = Some(why.to_string());
        self.lost_in_deal = Some(m.deal_number);
    }

    /// Après la perte du joueur principal, le reconstruit à la donne suivante.
    fn rebuild_if_due(&mut self, m: &Match) {
        let due = matches!(self.lost_in_deal, Some(deal) if deal != m.deal_number);
        if !due || self.primary.is_some() {
            return;
        }
        if let Some(spec) = &self.spec {
            if let Ok(player) = spec.build(self.seat.index()) {
                self.primary = Some(Tracked::new(player));
                self.missing = None;
                self.lost_in_deal = None;
            }
        }
    }
}

/// Action lisible d'un indice du moteur, dans la phase courante.
/// L'action de la session pour l'indice rendu par un joueur du moteur : enchère au schéma
/// v2 (TRU-06), carte 0–31.
fn from_engine(m: &Match, index: u8) -> Option<Action> {
    match m.phase() {
        crate::types::Phase::Bidding => Action::from_bid_index_v2(index),
        // Prise de la classique (CLA-03).
        crate::types::Phase::TakeRound1 | crate::types::Phase::TakeRound2 => crate::session::take_action(index),
        crate::types::Phase::Play => Action::from_legacy(LegacyAction::Card(index)),
        _ => None,
    }
}

/// Le cœur ne doit jamais dépendre du réseau pour jouer.
fn refuse_sidecar(spec: &AgentSpec) -> Result<(), AgentError> {
    let uses_worlds = matches!(spec.play.method.as_str(), "isdd" | "dmc_then_isdd")
        || spec.bid.strategy == "rollout";
    if uses_worlds && spec.worlds.kind == WorldSourceKind::Sidecar {
        return Err(AgentError::Unsupported(
            "the playgen HTTP sidecar is not allowed in a session: use worlds.source = \"uniform\" or \"playgen\"".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use colver_core::card::{card_to_bit, CardIter};
    use crate::rng::SplitMix64;
    use crate::session::UPSTREAM_LEGACY;

    /// Même match, cartes cachées pour `seat` redistribuées au hasard.
    fn other_world(m: &Match, seat: Seat, rng: &mut SplitMix64) -> Match {
        let mut world = m.clone();
        let others: Vec<usize> = (0..4).filter(|&s| s != seat.index() as usize).collect();
        let mut pool: Vec<u8> = others.iter().flat_map(|&s| CardIter(m.state.hands[s])).collect();
        rng.shuffle(&mut pool);
        let mut cards = pool.into_iter();
        for &s in &others {
            let size = m.state.hands[s].count_ones() as usize;
            world.state.hands[s] = cards.by_ref().take(size).map(card_to_bit).fold(0, |a, b| a | b);
        }
        world
    }

    /// GEN-01 : après une générale (sans indice v1), le bot suit la donne et joue une
    /// carte légale, sans repli.
    #[test]
    fn bots_follow_a_deal_after_a_generale() {
        use crate::types::{Contract, Trump};
        let mut m = crate::session::tests::house_coinche(11);
        let seat = m.current_player().unwrap();
        let generale = Action::Bid { contract: Contract::Generale { trump: Trump::Spades } };
        m.apply_action(seat, generale, m.revision()).unwrap();
        let mut bots: Vec<Bot> =
            Seat::ALL.into_iter().map(|s| Bot::from_toml(s, FALLBACK_SPEC, Duration::from_secs(5))).collect();
        for _ in 0..8 {
            let current = m.current_player().unwrap();
            let bot = &mut bots[current.index() as usize];
            let decision = bot.decide(&m).unwrap();
            // Déclaration d'annonce (ANN-03) : règle fixe, pas de joueur consulté.
            assert!(matches!(decision.source, DecisionSource::Primary | DecisionSource::Forced | DecisionSource::Rule), "{:?}", decision.source);
            assert!(m.legal_actions(current).contains(&decision.action));
            m.apply_action(current, decision.action, m.revision()).unwrap();
        }
    }

    /// TRU-07, puis TRU-06 : face à une enchère TA ou SA comme pendant le contrat, le joueur
    /// principal du bot décide, quelle que soit sa méthode acceptée sous tes règles, et la
    /// donne va à son terme.
    #[test]
    fn bots_play_all_trump_and_no_trump_deals_with_their_primary_player() {
        use crate::types::{Contract, Trump};
        let specs = [
            FALLBACK_SPEC.to_string(),
            "[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"rule\"\n".to_string(),
            "[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"isdd\"\ndeterminizations = 4\n[worlds]\nsource = \"uniform\"\n".to_string(),
            "[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"smart_ismcts\"\ntime_ms = 20\n".to_string(),
        ];
        for spec in &specs {
            for (k, trump) in [Trump::AllTrump, Trump::NoTrump].into_iter().enumerate() {
                let mut m = crate::session::tests::house_coinche(13 + k as u64);
                let seat = m.current_player().unwrap();
                let bid = Action::Bid { contract: Contract::Points { value: 100, trump } };
                m.apply_action(seat, bid, m.revision()).unwrap();
                let mut bots: Vec<Bot> =
                    Seat::ALL.into_iter().map(|s| Bot::from_toml(s, spec, Duration::from_secs(30))).collect();
                assert!(bots.iter().all(|b| b.degraded().is_none()), "{spec}");
                let (mut chosen, mut not_first) = (0, 0);
                while m.phase() != crate::types::Phase::DealOver {
                    let current = m.current_player().unwrap();
                    let decision = bots[current.index() as usize].decide(&m).unwrap();
                    let legal = m.legal_actions(current);
                    assert!(legal.contains(&decision.action));
                    // Les déclarations d'annonces suivent une règle fixe (ANN-03).
                    if legal.len() > 1 && !legal[0].is_declaration() {
                        assert_eq!(decision.source, DecisionSource::Primary, "{spec} {trump:?}");
                        if m.phase() != crate::types::Phase::Bidding {
                            chosen += 1;
                            not_first += usize::from(decision.action != legal[0]);
                        }
                    }
                    m.apply_action(current, decision.action, m.revision()).unwrap();
                }
                assert!(m.state.contract.value > 0, "{spec} {trump:?}");
                assert!(chosen > 0 && not_first > 0, "{spec} {trump:?} : {chosen} {not_first}");
            }
        }
    }

    /// TRU-07, TRU-06 : une spec à modèle (entraîné sous `upstream_legacy`) n'est pas consultée
    /// dans un match dont les enchères dépassent le schéma v1 (TA, SA, générale) : le secours
    /// heuristique joue toute la donne, raison `no_primary`. Sous un profil couleur seule, elle
    /// reste consultée. Le joueur principal est ici heuristique, la spec seule (analysée, jamais
    /// chargée) porte le modèle.
    #[test]
    fn a_spec_with_a_model_sits_out_matches_beyond_schema_v1() {
        use colver_core::ruleset::{Options, Profile, Ruleset};
        let with_model = AgentSpec::from_toml_str("[play]\nmethod = \"dmc\"\nmodel = \"m.bin\"\n").unwrap();
        let colour_only = Options { all_trump_no_trump: false, generale: false, ..Options::defaults(Profile::HouseCoinche) };
        let matches = [
            (crate::session::tests::house_coinche(17), false),
            (Match::start(Ruleset::for_evaluation(Profile::HouseCoinche, colour_only).unwrap(), 17).0, true),
        ];
        for (mut m, consulted) in matches {
            let mut bots: Vec<Bot> = Seat::ALL
                .into_iter()
                .map(|s| {
                    let player = AgentSpec::from_toml_str(FALLBACK_SPEC).unwrap().build(s.index()).unwrap();
                    let mut bot = Bot::with_player(s, player, Duration::from_secs(5));
                    bot.spec = Some(with_model.clone());
                    bot
                })
                .collect();
            let mut asked = 0;
            while m.phase() != crate::types::Phase::DealOver {
                let current = m.current_player().unwrap();
                let decision = bots[current.index() as usize].decide(&m).unwrap();
                let legal = m.legal_actions(current);
                // Les déclarations d'annonces suivent une règle fixe (ANN-03).
                if legal.len() > 1 && !legal[0].is_declaration() {
                    asked += 1;
                    if consulted {
                        assert_eq!(decision.source, DecisionSource::Primary);
                    } else {
                        let DecisionSource::Fallback(FallbackReason::NoPrimary(why)) = &decision.source else {
                            panic!("{:?}", decision.source);
                        };
                        assert!(why.contains("beyond schema v1"), "{why}");
                    }
                }
                m.apply_action(current, decision.action, m.revision()).unwrap();
            }
            assert!(asked > 0);
        }
    }

    /// TRU-06 : sous `house_coinche` (TA/SA permis), les bots du moteur annoncent eux-mêmes
    /// TA et SA, de leur joueur principal, et les donnes vont à leur terme.
    #[test]
    fn engine_bots_announce_all_trump_and_no_trump() {
        let mut modes = [0usize; 3]; // couleur, TA, SA
        for seed in 0..60u64 {
            let mut m = crate::session::tests::house_coinche(1_000 + seed);
            let mut bots: Vec<Bot> =
                Seat::ALL.into_iter().map(|s| Bot::from_toml(s, FALLBACK_SPEC, Duration::from_secs(5))).collect();
            while m.phase() != crate::types::Phase::DealOver {
                let current = m.current_player().unwrap();
                let decision = bots[current.index() as usize].decide(&m).unwrap();
                // Déclaration d'annonce (ANN-03) : règle fixe, pas de joueur consulté.
            assert!(matches!(decision.source, DecisionSource::Primary | DecisionSource::Forced | DecisionSource::Rule), "{:?}", decision.source);
                m.apply_action(current, decision.action, m.revision()).unwrap();
            }
            if m.state.contract.value > 0 {
                modes[match m.state.contract.trump {
                    t if t == colver_core::state::TRUMP_ALL => 1,
                    t if t == colver_core::state::TRUMP_NONE => 2,
                    _ => 0,
                }] += 1;
            }
        }
        assert!(modes.iter().all(|&n| n > 0), "{modes:?}");
    }

    fn trump_index(trump: crate::types::Trump) -> u8 {
        match trump {
            crate::types::Trump::AllTrump => colver_core::state::TRUMP_ALL,
            crate::types::Trump::NoTrump => colver_core::state::TRUMP_NONE,
            _ => unreachable!(),
        }
    }

    /// Aucun bot ne lit l'état complet : la position qu'il reçoit ne dépend pas
    /// de la répartition réelle des cartes qu'il ne voit pas.
    #[test]
    fn masked_position_ignores_hidden_cards() {
        let mut rng = SplitMix64::new(0xB075);
        let mut checked = 0;
        for seed in 0..6u64 {
            let (mut m, _) = Match::create(UPSTREAM_LEGACY, seed).unwrap();
            for _ in 0..200 {
                if m.phase() == crate::types::Phase::MatchOver {
                    break;
                }
                if m.stage == Stage::InDeal {
                    for seat in Seat::ALL {
                        let mine = masked(&m.state, seat, None);
                        assert_eq!(mine.hands[seat.index() as usize], m.state.hands[seat.index() as usize]);
                        for s in 0..4 {
                            assert_eq!(mine.hands[s].count_ones(), m.state.hands[s].count_ones());
                        }
                        let all = mine.hands.iter().fold(0, |a, h| a | h);
                        assert_eq!(all | m.state.played_cards, colver_core::card::ALL_CARDS);
                        let world = other_world(&m, seat, &mut rng);
                        assert_eq!(masked(&world.state, seat, None), mine);
                        checked += 1;
                    }
                }
                let rev = m.revision();
                if m.phase() == crate::types::Phase::DealOver {
                    m.start_next_deal(rev).unwrap();
                } else {
                    let seat = m.current_player().unwrap();
                    let legal = m.legal_actions(seat);
                    m.apply_action(seat, legal[rng.below(legal.len() as u64) as usize], rev).unwrap();
                }
            }
        }
        assert!(checked > 2_000, "{checked}");
    }

    /// Et un vrai bot de recherche décide la même chose dans les deux mondes.
    #[test]
    fn bot_decisions_ignore_hidden_cards() {
        let spec = "[bid]\nstrategy = \"improved_v2\"\n[play]\nmethod = \"isdd\"\ndeterminizations = 6\n[worlds]\nsource = \"uniform\"\n";
        let mut rng = SplitMix64::new(0xD0D0);
        let mut compared = 0;
        for seed in 0..3u64 {
            let (mut m, _) = Match::create(UPSTREAM_LEGACY, seed).unwrap();
            for _ in 0..60 {
                if m.stage != Stage::InDeal {
                    break;
                }
                let seat = m.current_player().unwrap();
                let world = other_world(&m, seat, &mut rng);
                let mut a = Bot::from_toml(seat, spec, Duration::from_secs(30));
                let mut b = Bot::from_toml(seat, spec, Duration::from_secs(30));
                assert_eq!(a.degraded(), None);
                let da = a.decide(&m).unwrap();
                let db = b.decide(&world).unwrap();
                assert_eq!(da.action, db.action);
                assert_eq!(da.source, db.source);
                compared += 1;
                let rev = m.revision();
                m.apply_action(seat, da.action, rev).unwrap();
            }
        }
        assert!(compared >= 60, "{compared}");
    }
}
