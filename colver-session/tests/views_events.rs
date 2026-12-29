//! SES-03 : vues filtrées et événements.

use std::collections::HashSet;

use colver_session::{
    Action, Audience, Card, CoincheLevel, Contract, Event, Match, Phase, PlayerView, Seat,
    Transition, UPSTREAM_LEGACY,
};

/// Graine reconnaissable : elle ne doit apparaître dans aucune sortie.
const SECRET_SEED: u64 = 9_876_543_210_123_456_789;

struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// Joue un match en actions légales aléatoires et appelle `check` après chaque
/// opération acceptée (et une fois après la création).
fn play(seed: u64, mut check: impl FnMut(&Match, &Transition)) {
    let (mut m, first) = Match::create(UPSTREAM_LEGACY, seed).unwrap();
    check(&m, &first);
    let mut rng = Lcg(seed);
    for _ in 0..5_000 {
        let rev = m.revision();
        let t = match m.phase() {
            Phase::MatchOver => return,
            Phase::DealOver => m.start_next_deal(rev).unwrap(),
            _ => {
                let seat = m.current_player().unwrap();
                let legal = m.legal_actions(seat);
                m.apply_action(seat, legal[rng.below(legal.len())], rev).unwrap()
            }
        };
        check(&m, &t);
    }
    panic!("le match ne se termine pas");
}

fn quoted(card: Card) -> String {
    format!("\"{card}\"")
}

#[test]
fn views_never_contain_hidden_cards_or_the_seed() {
    let mut views = 0;
    for seed in [SECRET_SEED, 1, 2, 3] {
        play(seed, |m, _| {
            for seat in Seat::ALL {
                let json = serde_json::to_string(&m.observe(seat)).unwrap();
                for other in Seat::ALL.into_iter().filter(|&s| s != seat) {
                    for card in m.hand(other) {
                        assert!(!json.contains(&quoted(card)), "{card} de {other:?} visible par {seat:?}");
                    }
                }
                assert!(!json.contains(&SECRET_SEED.to_string()));
                views += 1;
            }
        });
    }
    assert!(views > 1_000, "{views}");
}

#[test]
fn public_events_hold_no_unplayed_card_and_private_hands_reach_only_their_seat() {
    let mut private_seen = 0;
    play(SECRET_SEED, |m, t| {
        let hidden: Vec<String> = Seat::ALL.iter().flat_map(|&s| m.hand(s)).map(quoted).collect();
        for record in &t.events {
            let json = serde_json::to_string(record).unwrap();
            assert!(!json.contains(&SECRET_SEED.to_string()));
            match (record.audience, &record.event) {
                (Audience::Seat(to), Event::HandDealt { seat, cards }) => {
                    assert_eq!(to, *seat);
                    assert_eq!(*cards, m.hand(*seat));
                    private_seen += 1;
                }
                (Audience::Seat(_), other) => panic!("événement privé inattendu : {other:?}"),
                (Audience::Public, Event::HandDealt { .. }) => panic!("main dans un événement public"),
                (Audience::Public, _) => {
                    for card in &hidden {
                        assert!(!json.contains(card), "{card} non jouée dans {json}");
                    }
                }
            }
        }
        for seat in Seat::ALL {
            let mine: Vec<Event> = t.events_for(seat);
            let hands = mine.iter().filter(|e| matches!(e, Event::HandDealt { .. })).count();
            let expected = t.events.iter().filter(|r| r.audience == Audience::Seat(seat)).count();
            assert_eq!(hands, expected, "chaque siège ne reçoit que sa main");
        }
        assert!(t.public_events().iter().all(|e| !matches!(e, Event::HandDealt { .. })));
    });
    assert!(private_seen >= 8, "{private_seen}");
}

/// Les événements racontent la même partie que les vues.
#[test]
fn events_tell_the_same_story_as_views() {
    for seed in [4, 5, 6] {
        let (mut cards_played, mut tricks, mut deals) = (0u32, 0u32, 0u32);
        play(seed, |m, t| {
            let view = m.observe(Seat::South);
            assert_eq!(view.revision, t.revision);
            for event in t.public_events() {
                match event {
                    Event::DealStarted { deal_number, dealer, turned_card } => {
                        assert_eq!((deal_number, dealer), (view.deal_number, view.dealer));
                        assert_eq!(turned_card, None, "pas de retourne sous upstream_legacy");
                        assert!(view.bids.is_empty() && view.contract.is_none());
                    }
                    Event::PlayerActed { seat, action } => {
                        if let Action::PlayCard { .. } = action {
                            cards_played += 1;
                        } else {
                            assert!(view.bids.iter().any(|b| b.seat == seat && b.action == action));
                        }
                    }
                    Event::ContractSet { contract } => assert_eq!(Some(contract), view.contract),
                    Event::Belote { seat, rebelote } => {
                        assert!(view.belotes.iter().any(|b| b.seat == seat && (b.rebelote || !rebelote)));
                    }
                    Event::TrickWon { number, trick } => {
                        tricks += 1;
                        assert_eq!(Some(trick.clone()), view.last_trick);
                        assert_eq!(trick.cards.len(), 4);
                        assert_eq!(i32::from(number), view.tricks_won.ns + view.tricks_won.ew);
                    }
                    Event::DealEnded { result, match_scores } => {
                        deals += 1;
                        assert_eq!(Some(&result), view.deals.last());
                        assert_eq!(match_scores, view.match_scores);
                    }
                    Event::MatchEnded { winner, match_scores } => {
                        assert_eq!(Some(winner), view.winner);
                        assert_eq!(match_scores, view.match_scores);
                        assert_eq!(view.phase, Phase::MatchOver);
                    }
                    Event::HandDealt { .. } => unreachable!(),
                    Event::AnnouncementProposed { .. }
                    | Event::AnnouncementDeclared { .. }
                    | Event::AnnouncementsResolved { .. } => unreachable!("pas d'annonces sous upstream_legacy"),
                }
            }
        });
        let played_deals = deals; // donnes annulées comprises
        assert!(played_deals >= 1);
        assert_eq!(cards_played, tricks * 4, "un pli toutes les quatre cartes");
        assert_eq!(tricks % 8, 0, "huit plis par donne jouée");
    }
}

#[test]
fn views_at_key_moments() {
    let (mut m, _) = Match::create(UPSTREAM_LEGACY, 77).unwrap();
    let dealer = m.dealer();
    let opener = dealer.next();
    for seat in Seat::ALL {
        let v = m.observe(seat);
        assert_eq!(v.phase, Phase::Bidding);
        assert_eq!(v.own_hand, m.hand(seat));
        assert_eq!((v.hand_sizes.north, v.hand_sizes.east, v.hand_sizes.south, v.hand_sizes.west), (8, 8, 8, 8));
        assert!(v.contract.is_none() && v.current_trick.is_none() && v.last_trick.is_none());
        assert_eq!(v.current_player, Some(opener));
        assert_eq!(v.legal_actions.is_empty(), seat != opener);
        assert_eq!(v.ruleset, UPSTREAM_LEGACY);
    }

    // 100 cœur par le premier à parler, puis trois passes.
    let bid = Action::Bid {
        contract: Contract::Points { value: 100, trump: colver_session::Trump::Hearts },
    };
    let rev = m.revision();
    m.apply_action(opener, bid, rev).unwrap();
    for _ in 0..3 {
        let seat = m.current_player().unwrap();
        let rev = m.revision();
        m.apply_action(seat, Action::Pass, rev).unwrap();
    }
    let v = m.observe(Seat::North);
    assert_eq!(v.phase, Phase::Play);
    assert_eq!(v.bids.len(), 4);
    let contract = v.contract.unwrap();
    assert_eq!((contract.bidder, contract.coinche), (opener, CoincheLevel::None));
    assert_eq!(contract.contract, Contract::Points { value: 100, trump: colver_session::Trump::Hearts });
    let trick = v.current_trick.unwrap();
    assert_eq!((trick.leader, trick.cards.len(), trick.winner), (opener, 0, None));

    // Une carte : visible dans le pli en cours, retirée de la main.
    let card = match m.legal_actions(opener)[0] {
        Action::PlayCard { card } => card,
        other => panic!("{other:?}"),
    };
    let rev = m.revision();
    m.apply_action(opener, Action::PlayCard { card }, rev).unwrap();
    let v = m.observe(opener.partner());
    let trick = v.current_trick.unwrap();
    assert_eq!(trick.cards.len(), 1);
    assert_eq!((trick.cards[0].seat, trick.cards[0].card), (opener, card));
    assert!(!m.observe(opener).own_hand.contains(&card));

    // Fin de la donne : plus de pli en cours, dernier pli et points complets.
    while m.phase() == Phase::Play {
        let seat = m.current_player().unwrap();
        let action = m.legal_actions(seat)[0];
        let rev = m.revision();
        m.apply_action(seat, action, rev).unwrap();
    }
    let v: PlayerView = m.observe(Seat::West);
    assert_eq!(v.phase, Phase::DealOver);
    assert!(v.current_trick.is_none() && v.current_player.is_none() && v.legal_actions.is_empty());
    assert!(v.last_trick.unwrap().winner.is_some());
    assert_eq!(v.tricks_won.ns + v.tricks_won.ew, 8);
    let points = v.trick_points.ns + v.trick_points.ew;
    assert!(points == 162 || points == 252, "{points}");
    assert_eq!(v.deals.len(), 1);
    assert!(v.own_hand.is_empty());
}

#[test]
fn views_and_events_round_trip_through_json() {
    let mut seen_events = HashSet::new();
    play(8, |m, t| {
        for seat in Seat::ALL {
            let view = m.observe(seat);
            let back: PlayerView = serde_json::from_str(&serde_json::to_string(&view).unwrap()).unwrap();
            assert_eq!(back, view);
        }
        let back: Transition = serde_json::from_str(&serde_json::to_string(t).unwrap()).unwrap();
        assert_eq!(&back, t);
        for record in &t.events {
            let json = serde_json::to_value(&record.event).unwrap();
            seen_events.insert(json["type"].as_str().unwrap().to_string());
        }
    });
    for kind in ["deal_started", "hand_dealt", "player_acted", "contract_set", "trick_won", "deal_ended", "match_ended"] {
        assert!(seen_events.contains(kind), "{kind} jamais produit");
    }
}
