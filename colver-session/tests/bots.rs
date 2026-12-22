//! SES-05 : bots dans la session (T16).
#![cfg(feature = "bots")]

use std::thread;
use std::time::Duration;

use colver_core::agent::{AgentError, Decision, MatchContext, Player};
use colver_core::state::GameState;
use colver_session::{
    Bot, DecisionSource, ErrorCode, FallbackReason, Match, Phase, Seat, SessionError,
    UPSTREAM_LEGACY,
};

const ISDD_UNIFORM: &str = "[bid]\nstrategy = \"improved_v2\"\n[play]\nmethod = \"isdd\"\ndeterminizations = 3\n[worlds]\nsource = \"uniform\"\n";
const RULE_BOT: &str = "[bid]\nstrategy = \"improved_v2\"\n[play]\nmethod = \"rule\"\n";

/// Joue `m` jusqu'à ce que `seat` ait la main, en premières actions légales.
fn advance_to(m: &mut Match, seat: Seat) {
    while m.current_player() != Some(seat) {
        let rev = m.revision();
        if m.phase() == Phase::DealOver {
            m.start_next_deal(rev).unwrap();
            continue;
        }
        let s = m.current_player().unwrap();
        let a = m.legal_actions(s)[0];
        m.apply_action(s, a, rev).unwrap();
    }
}

/// Un humain scripté au sud, trois bots : la partie va au bout, chaque coup de
/// bot est accepté, et les bots qui ont un joueur principal s'en servent.
#[test]
fn one_human_and_three_bots_finish_a_match() {
    let (mut m, _) = Match::create(UPSTREAM_LEGACY, 2026).unwrap();
    let deadline = Duration::from_secs(20);
    let mut bots = [
        Some(Bot::from_toml(Seat::North, ISDD_UNIFORM, deadline)),
        Some(Bot::from_toml(Seat::East, RULE_BOT, deadline)),
        None, // sud : humain
        Some(Bot::heuristic(Seat::West)),
    ];
    assert_eq!(bots[0].as_ref().unwrap().degraded(), None);
    assert_eq!(bots[1].as_ref().unwrap().degraded(), None);
    let (mut primary, mut forced, mut human) = (0, 0, 0);
    for _ in 0..20_000 {
        let rev = m.revision();
        match m.phase() {
            Phase::MatchOver => break,
            Phase::DealOver => {
                m.start_next_deal(rev).unwrap();
                continue;
            }
            _ => {}
        }
        let seat = m.current_player().unwrap();
        let action = match &mut bots[seat.index() as usize] {
            Some(bot) => {
                let d = bot.decide(&m).expect("c'est son tour");
                match (&d.source, seat) {
                    (DecisionSource::Primary, Seat::North | Seat::East) => primary += 1,
                    (DecisionSource::Forced, _) => forced += 1,
                    (DecisionSource::Fallback(FallbackReason::NoPrimary(_)), Seat::West) => {}
                    (other, _) => panic!("{seat:?} : source inattendue {other:?}"),
                }
                d.action
            }
            None => {
                human += 1;
                m.legal_actions(seat)[0]
            }
        };
        m.apply_action(seat, action, rev).expect("un bot ne propose qu'une action légale");
    }
    assert_eq!(m.phase(), Phase::MatchOver);
    assert!(primary > 50 && forced > 10 && human > 50, "{primary} {forced} {human}");
}

/// Joueur de test : `behaviour` décide de ce que fait `decide`.
struct Fake {
    seat: u8,
    behaviour: fn(&GameState) -> Result<u8, AgentError>,
}

impl Player for Fake {
    fn label(&self) -> &str {
        "fake"
    }
    fn seat(&self) -> u8 {
        self.seat
    }
    fn init_deal(&mut self, _state: &GameState) {}
    fn observe(&mut self, _state_before: &GameState, _player: u8, _action: u8) {}
    fn decide(&mut self, state: &GameState, _ctx: &MatchContext) -> Result<Decision, AgentError> {
        Ok(Decision::bare((self.behaviour)(state)?, "fake"))
    }
}

fn first_legal(state: &GameState) -> u8 {
    state.legal_actions().trailing_zeros() as u8
}

fn bot_with(seat: Seat, behaviour: fn(&GameState) -> Result<u8, AgentError>, deadline: Duration) -> Bot {
    Bot::with_player(seat, Box::new(Fake { seat: seat.index(), behaviour }), deadline)
}

/// Une position où le siège a plusieurs actions légales (pas de coup forcé).
fn position_for(seat: Seat) -> Match {
    let (mut m, _) = Match::create(UPSTREAM_LEGACY, 31).unwrap();
    advance_to(&mut m, seat);
    assert!(m.legal_actions(seat).len() > 1);
    m
}

fn assert_legal(m: &Match, seat: Seat, bot: &mut Bot) -> DecisionSource {
    let d = bot.decide(m).unwrap();
    assert!(m.legal_actions(seat).contains(&d.action));
    d.source
}

#[test]
fn a_well_behaved_primary_is_used() {
    let m = position_for(Seat::East);
    let mut bot = bot_with(Seat::East, |s| Ok(first_legal(s)), Duration::from_secs(5));
    assert_eq!(assert_legal(&m, Seat::East, &mut bot), DecisionSource::Primary);
}

/// T16 : échéance dépassée → coup légal sans attendre le joueur principal.
#[test]
fn a_slow_primary_is_replaced_within_the_deadline() {
    let m = position_for(Seat::South);
    let slow = |s: &GameState| {
        thread::sleep(Duration::from_millis(800));
        Ok(first_legal(s))
    };
    let mut bot = bot_with(Seat::South, slow, Duration::from_millis(40));
    let d = bot.decide(&m).unwrap();
    assert_eq!(d.source, DecisionSource::Fallback(FallbackReason::Timeout));
    assert!(m.legal_actions(Seat::South).contains(&d.action));
    assert!(d.elapsed < Duration::from_millis(600), "{:?}", d.elapsed);
    // Le joueur perdu n'est pas réutilisé ; le bot continue sur son secours.
    assert!(bot.degraded().unwrap().contains("deadline"));
    assert!(matches!(
        assert_legal(&m, Seat::South, &mut bot),
        DecisionSource::Fallback(FallbackReason::NoPrimary(_))
    ));
}

#[test]
fn an_erroring_primary_falls_back_and_stays() {
    let m = position_for(Seat::West);
    let failing = |_: &GameState| Err(AgentError::Model("weights missing".into()));
    let mut bot = bot_with(Seat::West, failing, Duration::from_secs(5));
    let source = assert_legal(&m, Seat::West, &mut bot);
    assert!(matches!(source, DecisionSource::Fallback(FallbackReason::Error(ref e)) if e.contains("weights missing")));
    assert_eq!(bot.degraded(), None, "une erreur ponctuelle ne retire pas le joueur");
}

#[test]
fn an_illegal_primary_move_is_never_played() {
    let m = position_for(Seat::North);
    for behaviour in [|_: &GameState| Ok(200u8), |s: &GameState| {
        // Une action légale ailleurs mais pas ici : la plus haute non légale.
        let legal = s.legal_actions();
        Ok((0..43u8).rev().find(|&i| legal & (1u64 << i) == 0).unwrap())
    }] {
        let mut bot = bot_with(Seat::North, behaviour, Duration::from_secs(5));
        assert_eq!(
            assert_legal(&m, Seat::North, &mut bot),
            DecisionSource::Fallback(FallbackReason::IllegalAction)
        );
    }
}

#[test]
fn a_panicking_primary_falls_back() {
    let m = position_for(Seat::East);
    let mut bot = bot_with(Seat::East, |_| panic!("bot en panique (attendu par le test)"), Duration::from_secs(5));
    assert_eq!(assert_legal(&m, Seat::East, &mut bot), DecisionSource::Fallback(FallbackReason::Panic));
    assert!(bot.degraded().is_some());
}

/// T16 : modèle absent → le bot démarre sur son secours et le dit.
#[test]
fn a_missing_model_starts_the_fallback_bot() {
    let spec = "[bid]\nstrategy = \"nn\"\nmodel = \"models/n_existe_pas.bin\"\n[play]\nmethod = \"heuristic\"\n";
    let mut bot = Bot::from_toml(Seat::South, spec, Duration::from_secs(5));
    let why = bot.degraded().expect("joueur principal absent").to_string();
    assert!(why.contains("n_existe_pas"), "{why}");
    let m = position_for(Seat::South);
    assert!(matches!(
        assert_legal(&m, Seat::South, &mut bot),
        DecisionSource::Fallback(FallbackReason::NoPrimary(_))
    ));
}

#[test]
fn the_http_sidecar_and_broken_specs_are_refused() {
    let sidecar = "[play]\nmethod = \"isdd\"\n[worlds]\nsource = \"sidecar\"\nurl = \"http://127.0.0.1:9\"\n";
    let bot = Bot::from_toml(Seat::North, sidecar, Duration::from_secs(5));
    assert!(bot.degraded().unwrap().contains("sidecar"));
    // Sans `[worlds]`, la source par défaut est le sidecar : refusée aussi.
    let default_worlds = "[play]\nmethod = \"isdd\"\n";
    assert!(Bot::from_toml(Seat::North, default_worlds, Duration::from_secs(5)).degraded().is_some());
    let broken = "[bid]\nstrategy = \"psychic\"\n";
    assert!(Bot::from_toml(Seat::North, broken, Duration::from_secs(5)).degraded().is_some());
}

#[test]
fn a_bot_only_plays_on_its_turn() {
    let (mut m, _) = Match::create(UPSTREAM_LEGACY, 12).unwrap();
    let turn = m.current_player().unwrap();
    let mut other = Bot::heuristic(turn.next());
    assert_eq!(other.decide(&m).unwrap_err(), SessionError::new(ErrorCode::NotYourTurn));
    // Quatre passes : donne annulée, plus personne ne joue.
    for _ in 0..4 {
        let s = m.current_player().unwrap();
        let rev = m.revision();
        m.apply_action(s, colver_session::Action::Pass, rev).unwrap();
    }
    assert_eq!(other.decide(&m).unwrap_err(), SessionError::new(ErrorCode::WrongPhase));
}

/// Un bot créé après une restauration rattrape seul la donne en cours.
#[test]
fn a_bot_catches_up_after_a_restore() {
    let mut m = position_for(Seat::West);
    while m.phase() != Phase::Play {
        let s = m.current_player().unwrap();
        let mut bot = Bot::heuristic(s);
        let a = bot.decide(&m).unwrap().action;
        let rev = m.revision();
        m.apply_action(s, a, rev).unwrap();
    }
    for _ in 0..6 {
        let s = m.current_player().unwrap();
        let a = m.legal_actions(s)[0];
        let rev = m.revision();
        m.apply_action(s, a, rev).unwrap();
    }
    let restored = Match::restore(&m.snapshot()).unwrap();
    let seat = restored.current_player().unwrap();
    let mut bot = Bot::from_toml(seat, ISDD_UNIFORM, Duration::from_secs(20));
    let d = bot.decide(&restored).unwrap();
    assert!(restored.legal_actions(seat).contains(&d.action));
    assert!(matches!(d.source, DecisionSource::Primary | DecisionSource::Forced));
}
