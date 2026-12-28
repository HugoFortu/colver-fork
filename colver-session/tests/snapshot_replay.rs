//! SES-04 : snapshot de confiance, restauration, rejeu (T14).

use std::collections::HashSet;

use colver_session::{
    Action, ErrorCode, Match, Operation, Phase, Seat, SessionError, Transition, TrustedSnapshot,
    SNAPSHOT_VERSION, UPSTREAM_LEGACY,
};
use colver_core::ruleset::Ruleset;
use serde_json::Value;

struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// Prochaine opération aléatoire légale, ou `None` si le match est fini.
fn next_op(m: &Match, rng: &mut Lcg) -> Option<Operation> {
    match m.phase() {
        Phase::MatchOver => None,
        Phase::DealOver => Some(Operation::StartNextDeal),
        _ => {
            let seat = m.current_player().unwrap();
            let legal = m.legal_actions(seat);
            Some(Operation::Action { seat, action: legal[rng.below(legal.len())] })
        }
    }
}

fn apply(m: &mut Match, op: Operation) -> Transition {
    let rev = m.revision();
    m.apply(op, rev).expect("opération légale")
}

/// Snapshot → JSON → snapshot → restauration.
fn through_json(m: &Match) -> Match {
    let snapshot = m.snapshot();
    let json = serde_json::to_string(&snapshot).unwrap();
    let back: TrustedSnapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(back, snapshot);
    Match::restore(&back).expect("snapshot valide")
}

/// T14 : à chaque phase, la reprise redonne exactement le même match.
#[test]
fn restore_at_every_step_gives_the_same_match() {
    let mut phases = HashSet::new();
    for seed in [1u64, 2, 3] {
        let (mut m, _) = Match::create(UPSTREAM_LEGACY, seed).unwrap();
        let mut rng = Lcg(seed);
        loop {
            phases.insert(format!("{:?}", m.phase()));
            let restored = through_json(&m);
            assert_eq!(restored, m, "révision {}", m.revision());
            assert_eq!(restored.snapshot(), m.snapshot());
            match next_op(&m, &mut rng) {
                Some(op) => {
                    apply(&mut m, op);
                }
                None => break,
            }
        }
    }
    for phase in ["Bidding", "Play", "DealOver", "MatchOver"] {
        assert!(phases.contains(phase), "{phase} jamais sauvegardée");
    }
}

/// Après reprise, le match continue à l'identique : mêmes transitions, mêmes
/// vues, même légalité, même résultat final.
#[test]
fn restored_match_continues_identically() {
    let (mut original, _) = Match::create(UPSTREAM_LEGACY, 99).unwrap();
    let mut rng = Lcg(99);
    let mut checkpoints = 0;
    for step in 0.. {
        if step % 37 == 0 {
            checkpoints += 1;
            let mut copy = through_json(&original);
            let mut fork_rng = Lcg(rng.0);
            let mut probe = original.clone();
            loop {
                for seat in Seat::ALL {
                    assert_eq!(copy.observe(seat), probe.observe(seat));
                    assert_eq!(copy.legal_actions(seat), probe.legal_actions(seat));
                }
                let Some(op) = next_op(&probe, &mut fork_rng) else { break };
                assert_eq!(apply(&mut copy, op), apply(&mut probe, op));
            }
            assert_eq!(copy, probe);
            assert_eq!(copy.winner(), probe.winner());
        }
        match next_op(&original, &mut rng) {
            Some(op) => {
                apply(&mut original, op);
            }
            None => break,
        }
    }
    assert!(checkpoints >= 5, "{checkpoints}");
}

/// Rejouer le journal depuis la graine redonne l'état final (et chaque état intermédiaire).
#[test]
fn replaying_the_journal_rebuilds_the_match() {
    for seed in [7u64, 8] {
        let (mut m, _) = Match::create(UPSTREAM_LEGACY, seed).unwrap();
        let mut rng = Lcg(seed);
        let mut journal = Vec::new();
        let mut states = vec![m.clone()];
        while let Some(op) = next_op(&m, &mut rng) {
            apply(&mut m, op);
            journal.push(op);
            states.push(m.clone());
        }
        assert_eq!(Match::replay(UPSTREAM_LEGACY, seed, &journal).unwrap(), m);
        for k in (0..journal.len()).step_by(29) {
            assert_eq!(Match::replay(UPSTREAM_LEGACY, seed, &journal[..k]).unwrap(), states[k]);
        }
        // Le journal se sérialise et se relit à l'identique.
        let json = serde_json::to_string(&journal).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Operation>>(&json).unwrap(), journal);
        // Une autre graine ne rejoue pas ce journal jusqu'au bout.
        assert!(Match::replay(UPSTREAM_LEGACY, seed + 1000, &journal).is_err());
    }
}

#[test]
fn replay_stops_at_the_first_refused_operation() {
    let (m, _) = Match::create(UPSTREAM_LEGACY, 5).unwrap();
    let wrong = m.current_player().unwrap().next();
    let journal = [Operation::Action { seat: wrong, action: Action::Pass }];
    assert_eq!(
        Match::replay(UPSTREAM_LEGACY, 5, &journal).unwrap_err(),
        SessionError::new(ErrorCode::NotYourTurn)
    );
    assert_eq!(
        Match::replay(UPSTREAM_LEGACY, 5, &[Operation::StartNextDeal]).unwrap_err(),
        SessionError::new(ErrorCode::WrongPhase)
    );
    assert_eq!(
        Match::replay("house_coinche", 5, &[]).unwrap_err(),
        SessionError::new(ErrorCode::UnsupportedRuleset)
    );
}

/// Un match à mi-parcours, avec au moins une donne terminée et une donne en cours de jeu.
fn mid_match() -> Match {
    let (mut m, _) = Match::create(UPSTREAM_LEGACY, 42).unwrap();
    let mut rng = Lcg(42);
    while m.deal_results().iter().filter(|r| !r.voided).count() < 2 || m.phase() != Phase::Play {
        let op = next_op(&m, &mut rng).expect("match pas encore fini");
        apply(&mut m, op);
    }
    for _ in 0..5 {
        let op = next_op(&m, &mut rng).unwrap();
        apply(&mut m, op);
    }
    assert_eq!(m.phase(), Phase::Play);
    m
}

fn restore_value(value: &Value) -> Result<Match, SessionError> {
    let snapshot: TrustedSnapshot = serde_json::from_value(value.clone()).expect("forme valide");
    Match::restore(&snapshot)
}

fn assert_restore_fails(value: &Value, code: ErrorCode) {
    assert_eq!(restore_value(value).unwrap_err(), SessionError::new(code), "{value}");
}

#[test]
fn incompatible_snapshots_are_rejected() {
    let good = serde_json::to_value(mid_match().snapshot()).unwrap();
    assert!(restore_value(&good).is_ok());
    for version in [0, SNAPSHOT_VERSION + 1] {
        let mut v = good.clone();
        v["snapshot_version"] = version.into();
        assert_restore_fails(&v, ErrorCode::SnapshotIncompatible);
    }
    // Profil que le moteur ne joue pas, ou option que le profil ne prévoit pas.
    for (key, value) in [
        ("profile", Value::from("house_coinche")),
        ("profile", Value::from("nope")),
        ("target", Value::from(1000)),
        ("generale", Value::from(true)),
    ] {
        let mut v = good.clone();
        v["ruleset"][key] = value;
        assert_restore_fails(&v, ErrorCode::UnsupportedRuleset);
    }
    // Règles changées depuis le snapshot : l'empreinte ne correspond plus.
    let mut v = good.clone();
    assert_eq!(v["ruleset_fingerprint"], Ruleset::UPSTREAM_LEGACY.fingerprint());
    v["ruleset_fingerprint"] = "0000000000000000".into();
    assert_restore_fails(&v, ErrorCode::SnapshotIncompatible);
    // Ancien format (v1) : `ruleset` était le seul nom du profil.
    let mut v = good.clone();
    v["snapshot_version"] = 1.into();
    v["ruleset"] = "upstream_legacy".into();
    v.as_object_mut().unwrap().remove("ruleset_fingerprint");
    assert!(serde_json::from_value::<TrustedSnapshot>(v).is_err());
}

#[test]
fn corrupted_snapshots_are_rejected() {
    let good = serde_json::to_value(mid_match().snapshot()).unwrap();
    let invalid = ErrorCode::InvalidSnapshot;
    let corrupt = |edit: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        edit(&mut v);
        v
    };

    // Mains : une carte en double, une main de 7 cartes.
    assert_restore_fails(&corrupt(&|v| v["hands"]["north"][0] = v["hands"]["east"][0].clone()), invalid);
    assert_restore_fails(&corrupt(&|v| { v["hands"]["west"].as_array_mut().unwrap().pop(); }), invalid);
    // Journal : action d'un mauvais siège, action ajoutée illégale, action retirée au milieu.
    assert_restore_fails(&corrupt(&|v| v["actions"][0]["seat"] = v["actions"][1]["seat"].clone()), invalid);
    assert_restore_fails(
        &corrupt(&|v| v["actions"].as_array_mut().unwrap().push(serde_json::json!({"seat":"north","action":{"type":"surcoinche"}}))),
        invalid,
    );
    assert_restore_fails(&corrupt(&|v| { v["actions"].as_array_mut().unwrap().remove(1); }), invalid);
    // Compteurs : révision trop petite, numéro de donne faux.
    assert_restore_fails(&corrupt(&|v| v["revision"] = 3.into()), invalid);
    assert_restore_fails(&corrupt(&|v| v["deal_number"] = 1.into()), invalid);
    // Donnes précédentes : rotation du donneur cassée, donne annulée qui marque, match déjà gagné.
    assert_restore_fails(&corrupt(&|v| v["dealer"] = v["previous_deals"][0]["dealer"].clone()), invalid);
    assert_restore_fails(&corrupt(&|v| v["previous_deals"][0]["dealer"] = v["dealer"].clone()), invalid);
    assert_restore_fails(&corrupt(&|v| v["previous_deals"][0]["number"] = 2.into()), invalid);
    assert_restore_fails(
        &corrupt(&|v| {
            v["previous_deals"][0]["voided"] = true.into();
            v["previous_deals"][0]["scores"]["ns"] = 10.into();
        }),
        invalid,
    );
    assert_restore_fails(&corrupt(&|v| v["previous_deals"][0]["scores"]["ns"] = 2500.into()), invalid);
    assert_restore_fails(&corrupt(&|v| v["previous_deals"][0]["scores"]["ew"] = i32::MAX.into()), invalid);
    // Graine du générateur illisible : erreur de forme, avant même la restauration.
    let bad_rng = corrupt(&|v| v["rng_state"] = "x".into());
    assert!(serde_json::from_value::<TrustedSnapshot>(bad_rng).is_err());
}

/// Mutations aléatoires du snapshot : jamais de panique ; un snapshot accepté
/// redonne un match cohérent (qui se resauvegarde et se restaure).
#[test]
fn fuzzed_snapshots_never_panic() {
    let good = serde_json::to_value(mid_match().snapshot()).unwrap();
    let cards: Vec<Value> = good["hands"].as_object().unwrap().values().flat_map(|h| h.as_array().unwrap().clone()).collect();
    let seats = ["north", "east", "south", "west"];
    let mut rng = Lcg(0xF022);
    let (mut accepted, mut rejected) = (0, 0);
    for _ in 0..3_000 {
        let mut v = good.clone();
        for _ in 0..1 + rng.below(3) {
            match rng.below(6) {
                0 => {
                    let seat = seats[rng.below(4)];
                    let i = rng.below(8);
                    v["hands"][seat][i] = cards[rng.below(cards.len())].clone();
                }
                1 => {
                    let n = v["actions"].as_array().unwrap().len();
                    if n > 0 {
                        v["actions"][rng.below(n)]["seat"] = seats[rng.below(4)].into();
                    }
                }
                2 => {
                    let n = v["actions"].as_array().unwrap().len();
                    if n > 0 {
                        v["actions"].as_array_mut().unwrap().truncate(rng.below(n));
                    }
                }
                3 => v["revision"] = (rng.below(400) as u64).into(),
                4 => v["dealer"] = seats[rng.below(4)].into(),
                _ => v["rng_state"] = rng.0.to_string().into(),
            }
        }
        match restore_value(&v) {
            Ok(m) => {
                accepted += 1;
                assert_eq!(Match::restore(&m.snapshot()).unwrap(), m);
            }
            Err(e) => {
                rejected += 1;
                assert!(matches!(e.code, ErrorCode::InvalidSnapshot), "{e:?}");
            }
        }
    }
    assert!(accepted > 0 && rejected > 0, "{accepted} acceptés, {rejected} refusés");
}
