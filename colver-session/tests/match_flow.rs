//! SES-02 : match validé sous `upstream_legacy`.

use std::collections::HashSet;

use colver_core::match_end::{match_winner, MATCH_TARGET};
use colver_session::{
    Action, ByTeam, Card, Contract, ErrorCode, Match, Phase, Seat, SessionError, Team, Trump,
    UPSTREAM_LEGACY,
};

fn new_match(seed: u64) -> Match {
    Match::create(UPSTREAM_LEGACY, seed).expect("profil accepté").0
}

fn points(value: u16, trump: Trump) -> Action {
    Action::Bid {
        contract: Contract::Points { value, trump },
    }
}

/// Politique scriptée : le premier à parler prend à 80 (première enchère
/// légale), les autres passent ; au jeu, première carte légale.
fn scripted_action(m: &Match) -> (Seat, Action) {
    let seat = m.current_player().expect("un joueur est attendu");
    let legal = m.legal_actions(seat);
    let opening = legal
        .iter()
        .find(|a| matches!(a, Action::Bid { contract: Contract::Points { value: 80, .. } }));
    let action = match m.phase() {
        Phase::Bidding => *opening.unwrap_or(&Action::Pass),
        _ => legal[0],
    };
    (seat, action)
}

/// Joue l'opération suivante du script (action ou donne suivante).
fn step(m: &mut Match) {
    let rev = m.revision();
    let new_rev = match m.phase() {
        Phase::DealOver => m.start_next_deal(rev),
        _ => {
            let (seat, action) = scripted_action(m);
            m.apply_action(seat, action, rev)
        }
    }
    .expect("opération scriptée acceptée")
    .revision;
    assert_eq!(new_rev, rev + 1);
    assert_eq!(m.revision(), rev + 1);
}

fn play_to_end(m: &mut Match) {
    for _ in 0..100_000 {
        if m.phase() == Phase::MatchOver {
            return;
        }
        step(m);
    }
    panic!("le match ne se termine pas");
}

/// Joue jusqu'à la première carte de la donne en cours.
fn play_until_card_phase(m: &mut Match) {
    while m.phase() == Phase::Bidding {
        step(m);
    }
    assert_eq!(m.phase(), Phase::Play);
}

/// L'opération doit échouer avec `code` sans rien changer au match.
fn assert_rejected<T: std::fmt::Debug>(
    m: &mut Match,
    code: ErrorCode,
    op: impl FnOnce(&mut Match) -> Result<T, SessionError>,
) {
    let before = m.clone();
    let err = op(m).expect_err("l'opération doit être refusée");
    assert_eq!(err, SessionError::new(code));
    assert_eq!(*m, before, "un refus ne doit rien changer");
}

fn assert_fresh_deal(m: &Match) {
    let mut all = HashSet::new();
    for seat in Seat::ALL {
        let hand = m.hand(seat);
        assert_eq!(hand.len(), 8);
        all.extend(hand);
    }
    assert_eq!(all.len(), 32);
}

#[test]
fn scripted_match_runs_to_the_target() {
    let mut m = new_match(2026);
    assert_eq!(m.phase(), Phase::Bidding);
    assert_eq!(m.deal_number(), 1);
    assert_eq!(m.current_player(), Some(m.dealer().next()));
    assert_fresh_deal(&m);
    let first_dealer = m.dealer();

    play_to_end(&mut m);

    let results = m.deal_results();
    assert!(results.len() >= 2, "{} donnes", results.len());
    let mut cumulative = [0i32; 2];
    for (k, r) in results.iter().enumerate() {
        assert_eq!(r.number as usize, k + 1);
        assert_eq!(r.dealer.index(), (first_dealer.index() + k as u8) % 4, "rotation");
        assert!(!r.voided);
        // Contrat à 80 non coinché : 162 points de cartes + 80, plus belote ou capot.
        assert!(r.scores.ns + r.scores.ew >= 242, "{r:?}");
        if k + 1 < results.len() {
            assert!(cumulative[0] < MATCH_TARGET && cumulative[1] < MATCH_TARGET);
        }
        cumulative[0] += r.score(Team::Ns);
        cumulative[1] += r.score(Team::Ew);
    }
    assert_eq!([m.score(Team::Ns), m.score(Team::Ew)], cumulative);
    let winner = match_winner(cumulative).and_then(Team::from_index);
    assert!(winner.is_some());
    assert_eq!(m.winner(), winner);
    assert_eq!(m.phase(), Phase::MatchOver);
    assert_eq!(m.current_player(), None);
    for seat in Seat::ALL {
        assert!(m.legal_actions(seat).is_empty());
    }

    // Après la fin : plus aucune opération, quelle que soit la révision.
    let rev = m.revision();
    for r in [rev, rev + 1, 0] {
        assert_rejected(&mut m, ErrorCode::MatchOver, |m| m.apply_action(Seat::North, Action::Pass, r));
        assert_rejected(&mut m, ErrorCode::MatchOver, |m| m.start_next_deal(r));
    }
}

#[test]
fn four_passes_void_the_deal_and_rotate_the_dealer() {
    let mut m = new_match(11);
    let dealer = m.dealer();
    let hands_before: Vec<Vec<Card>> = Seat::ALL.iter().map(|&s| m.hand(s)).collect();
    for _ in 0..4 {
        let seat = m.current_player().unwrap();
        let rev = m.revision();
        m.apply_action(seat, Action::Pass, rev).unwrap();
    }
    assert_eq!(m.phase(), Phase::DealOver);
    assert_eq!(m.current_player(), None);
    let r = m.deal_results()[0];
    assert!(r.voided);
    assert_eq!(r.scores, ByTeam::default());
    assert_eq!((m.score(Team::Ns), m.score(Team::Ew)), (0, 0));

    // Entre deux donnes, aucun joueur n'agit.
    let rev = m.revision();
    assert_rejected(&mut m, ErrorCode::WrongPhase, |m| m.apply_action(dealer.next(), Action::Pass, rev));

    m.start_next_deal(rev).unwrap();
    assert_eq!(m.phase(), Phase::Bidding);
    assert_eq!(m.deal_number(), 2);
    assert_eq!(m.dealer(), dealer.next());
    assert_eq!(m.current_player(), Some(dealer.next().next()));
    assert_fresh_deal(&m);
    let hands_after: Vec<Vec<Card>> = Seat::ALL.iter().map(|&s| m.hand(s)).collect();
    assert_ne!(hands_before, hands_after, "nouvelle distribution");
}

#[test]
fn same_seed_same_match() {
    assert_eq!(new_match(5), new_match(5));
    let mut a = new_match(5);
    let mut b = new_match(5);
    play_to_end(&mut a);
    play_to_end(&mut b);
    assert_eq!(a, b);
    let differs = (0..20u64).any(|s| {
        let (x, y) = (new_match(s), new_match(s + 1000));
        x.hand(Seat::North) != y.hand(Seat::North)
    });
    assert!(differs);
    let dealers: HashSet<Seat> = (0..40u64).map(|s| new_match(s).dealer()).collect();
    assert_eq!(dealers.len(), 4, "premier donneur tiré de la graine");
}

#[test]
fn unsupported_rulesets_are_rejected() {
    for name in ["house_coinche", "house_contree", "house_classic", "", "UPSTREAM_LEGACY", "upstream_legacy "] {
        assert_eq!(
            Match::create(name, 1).unwrap_err(),
            SessionError::new(ErrorCode::UnsupportedRuleset),
            "{name:?}"
        );
    }
}

#[test]
fn rejected_bidding_actions_change_nothing() {
    let mut m = new_match(3);
    let rev = m.revision();
    let turn = m.current_player().unwrap();
    let other = turn.next();

    assert_rejected(&mut m, ErrorCode::NotYourTurn, |m| m.apply_action(other, Action::Pass, rev));
    assert_rejected(&mut m, ErrorCode::StaleRevision, |m| m.apply_action(turn, Action::Pass, rev + 1));
    let card = m.hand(turn)[0];
    assert_rejected(&mut m, ErrorCode::WrongPhase, |m| {
        m.apply_action(turn, Action::PlayCard { card }, rev)
    });
    assert_rejected(&mut m, ErrorCode::WrongPhase, |m| m.start_next_deal(rev));
    for illegal in [
        Action::Coinche,
        Action::Surcoinche,
        points(70, Trump::Hearts),
        points(85, Trump::Hearts),
        points(170, Trump::Hearts),
        points(100, Trump::AllTrump),
        points(100, Trump::NoTrump),
        Action::Bid {
            contract: Contract::Generale { trump: Trump::Spades },
        },
    ] {
        assert_rejected(&mut m, ErrorCode::InvalidAction, |m| m.apply_action(turn, illegal, rev));
    }

    // Après une enchère à 100 cœur : 90 et 100 deviennent illégaux.
    m.apply_action(turn, points(100, Trump::Hearts), rev).unwrap();
    let rev = m.revision();
    let next = m.current_player().unwrap();
    assert_rejected(&mut m, ErrorCode::StaleRevision, |m| m.apply_action(next, Action::Pass, rev - 1));
    assert_rejected(&mut m, ErrorCode::InvalidAction, |m| m.apply_action(next, points(90, Trump::Spades), rev));
    assert_rejected(&mut m, ErrorCode::InvalidAction, |m| m.apply_action(next, points(100, Trump::Spades), rev));
    assert_rejected(&mut m, ErrorCode::InvalidAction, |m| m.apply_action(next, Action::Surcoinche, rev));
    // Le partenaire du preneur ne peut pas coincher son camp.
    let partner = turn.partner();
    assert_ne!(next, partner);
    m.apply_action(next, Action::Pass, rev).unwrap();
    let rev = m.revision();
    assert_eq!(m.current_player(), Some(partner));
    assert_rejected(&mut m, ErrorCode::InvalidAction, |m| m.apply_action(partner, Action::Coinche, rev));
}

#[test]
fn rejected_play_actions_change_nothing() {
    let mut m = new_match(8);
    play_until_card_phase(&mut m);
    let rev = m.revision();
    let turn = m.current_player().unwrap();

    // Carte absente de la main : celle d'un autre joueur.
    let foreign = m.hand(turn.next())[0];
    assert_rejected(&mut m, ErrorCode::InvalidAction, |m| {
        m.apply_action(turn, Action::PlayCard { card: foreign }, rev)
    });
    // Le joueur suivant ne peut pas jouer avant son tour, même une carte à lui.
    let own_next = m.hand(turn.next())[0];
    assert_rejected(&mut m, ErrorCode::NotYourTurn, |m| {
        m.apply_action(turn.next(), Action::PlayCard { card: own_next }, rev)
    });
    assert_rejected(&mut m, ErrorCode::WrongPhase, |m| m.apply_action(turn, Action::Pass, rev));
    assert_rejected(&mut m, ErrorCode::WrongPhase, |m| {
        m.apply_action(turn, points(80, Trump::Clubs), rev)
    });

    // Une carte de la main mais illégale (fournir, couper…), dès qu'il en existe une.
    let mut found = false;
    for _ in 0..32 {
        if m.phase() != Phase::Play {
            break;
        }
        let seat = m.current_player().unwrap();
        let legal = m.legal_actions(seat);
        let illegal = m
            .hand(seat)
            .into_iter()
            .map(|card| Action::PlayCard { card })
            .find(|a| !legal.contains(a));
        if let Some(action) = illegal {
            let rev = m.revision();
            assert_rejected(&mut m, ErrorCode::InvalidAction, |m| m.apply_action(seat, action, rev));
            found = true;
            break;
        }
        step(&mut m);
    }
    assert!(found, "la donne scriptée doit contenir une carte illégale");
}

#[test]
fn legal_actions_are_exactly_the_accepted_ones() {
    let mut m = new_match(21);
    for _ in 0..3 {
        // Trois donnes : enchères et jeu.
        while m.phase() == Phase::Bidding || m.phase() == Phase::Play {
            let seat = m.current_player().unwrap();
            let legal = m.legal_actions(seat);
            assert!(!legal.is_empty());
            for other in Seat::ALL.into_iter().filter(|&s| s != seat) {
                assert!(m.legal_actions(other).is_empty());
            }
            for action in &legal {
                let mut probe = m.clone();
                let rev = probe.revision();
                probe.apply_action(seat, *action, rev).expect("une action légale est acceptée");
            }
            step(&mut m);
        }
        if m.phase() == Phase::MatchOver {
            break;
        }
        step(&mut m);
    }
}

/// Petit générateur pour le fuzzing (indépendant de celui de la session).
struct Fuzz(u64);

impl Fuzz {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn random_action(f: &mut Fuzz) -> Action {
    let trump = Trump::ALL[f.below(6) as usize];
    match f.below(8) {
        0 => Action::Pass,
        1 => Action::Coinche,
        2 => Action::Surcoinche,
        3 => Action::Bid {
            contract: Contract::Capot { trump },
        },
        4 => Action::Bid {
            contract: Contract::Generale { trump },
        },
        5 => {
            let values = [0, 10, 70, 80, 85, 90, 100, 120, 160, 170, 250, u16::MAX];
            points(values[f.below(values.len() as u64) as usize], trump)
        }
        _ => Action::PlayCard {
            card: Card::all().nth(f.below(32) as usize).unwrap(),
        },
    }
}

#[test]
fn fuzzing_never_panics_and_refusals_change_nothing() {
    let mut f = Fuzz(0x5E55_0002);
    let mut m = new_match(f.next());
    let (mut ops, mut accepted, mut matches) = (0u32, 0u32, 1u32);
    while ops < 120_000 {
        if m.phase() == Phase::MatchOver {
            m = new_match(f.next());
            matches += 1;
        }
        let rev = m.revision();
        let expected = match f.below(10) {
            0 => rev.wrapping_add(f.below(3)).wrapping_sub(1),
            1 => f.next(),
            _ => rev,
        };
        let before = m.clone();
        let (result, played) = if m.phase() == Phase::DealOver && f.below(4) != 0 {
            (m.start_next_deal(expected), None)
        } else {
            let seat = Seat::ALL[f.below(4) as usize];
            let (seat, action) = match m.current_player() {
                // Une fois sur deux, une action légale du joueur attendu, pour avancer.
                Some(turn) if f.below(2) == 0 => {
                    let legal = m.legal_actions(turn);
                    (turn, legal[f.below(legal.len() as u64) as usize])
                }
                _ => (seat, random_action(&mut f)),
            };
            (m.apply_action(seat, action, expected), Some((seat, action)))
        };
        match result {
            Ok(transition) => {
                let new_rev = transition.revision;
                // Oracle : seule la bonne révision passe, et seule une action légale.
                assert_eq!(expected, before.revision());
                assert_eq!(new_rev, before.revision() + 1);
                match played {
                    Some((seat, action)) => assert!(before.legal_actions(seat).contains(&action)),
                    None => assert_eq!(before.phase(), Phase::DealOver),
                }
                accepted += 1;
            }
            Err(_) => assert_eq!(m, before, "un refus ne doit rien changer"),
        }
        ops += 1;
    }
    assert!(accepted > 30_000, "{accepted} opérations acceptées");
    assert!(matches >= 2, "{matches} matchs");
}

/// T11 (RUL-03) : une donne passée en fin de match ne marque rien et ne termine
/// pas le match, même à un point de la cible du profil.
#[test]
fn voided_deal_next_to_the_target_does_not_end_the_match() {
    use colver_session::TrustedSnapshot;

    let pass_out = |m: &mut Match| {
        for _ in 0..4 {
            let seat = m.current_player().unwrap();
            let rev = m.revision();
            m.apply_action(seat, Action::Pass, rev).unwrap();
        }
    };
    let mut m = new_match(11);
    pass_out(&mut m);
    let rev = m.revision();
    m.start_next_deal(rev).unwrap();

    // Le match reprend avec Nord-Sud à 1 999 sur 2 000 : la donne 1 a marqué.
    let mut v = serde_json::to_value(m.snapshot()).unwrap();
    v["previous_deals"][0]["voided"] = false.into();
    v["previous_deals"][0]["scores"]["ns"] = (MATCH_TARGET - 1).into();
    let snapshot: TrustedSnapshot = serde_json::from_value(v.clone()).unwrap();
    let mut m = Match::restore(&snapshot).expect("match pas encore fini");
    assert_eq!(m.score(Team::Ns), MATCH_TARGET - 1);

    pass_out(&mut m);
    assert_eq!(m.phase(), Phase::DealOver, "la donne passée ne termine pas le match");
    assert_eq!(m.winner(), None);
    assert!(m.deal_results()[1].voided);
    assert_eq!((m.score(Team::Ns), m.score(Team::Ew)), (MATCH_TARGET - 1, 0));

    // À la cible exactement, le match était fini : le snapshot est refusé.
    v["previous_deals"][0]["scores"]["ns"] = MATCH_TARGET.into();
    let snapshot: TrustedSnapshot = serde_json::from_value(v).unwrap();
    assert_eq!(Match::restore(&snapshot).unwrap_err().code, ErrorCode::InvalidSnapshot);
}
