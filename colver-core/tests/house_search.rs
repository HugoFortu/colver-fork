//! SRCH-01 : la recherche et les joueurs sous tes règles (`house_coinche`).
//!
//! - aucun coup illégal joué, sur 10 000 donnes, par les joueurs qui recopient une part de la
//!   logique de jeu (`rule_player`, `rollout`, `maxi`) ni par le solveur ; ceux que le solveur
//!   explore sont vérifiés par une assertion dans sa boucle (active dans ces tests) ;
//! - un joueur IS-DD complet joue légalement ;
//! - les mondes tirés par la déterminisation respectent la sous-coupe obligatoire ;
//! - CON-01 : sous `house_contree`, les donnes se jouent et se marquent, IS-DD compris.

use colver_core::agent::isdd::IsDdPlayer;
use colver_core::agent::{CardPlayer, MatchContext};
use colver_core::card::*;
use colver_core::card_beliefs::CardBeliefs;
use colver_core::determinize::{determinize_greedy, determinize_weighted};
use colver_core::is_dd::IsDdConfig;
use colver_core::play::{apply_play, legal_plays, play_deduction};
use colver_core::bidding::GENERALE_VALUE;
use colver_core::ruleset::{LegalityPolicy, RulesetId, ScoringPolicy};
use colver_core::scoring::{compute_deal_score, score_deal, DealOutcome};
use colver_core::state::{Contract, GameState, Phase};
use colver_core::{maxi, rollout, rule_player, solver};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// `house_coinche` avec ses options par défaut (annonces, TA/SA, générale).
fn house_coinche() -> RulesetId {
    let id = RulesetId::from_raw(15);
    assert_eq!(id.rules().expect("règles connues").legality, LegalityPolicy::House);
    id
}

/// Une donne en phase de jeu sous tes règles : contrat 80 à l'atout et au camp tirés au hasard.
fn house_deal(rng: &mut StdRng) -> GameState {
    let mut deck: Vec<Card> = (0..32).collect();
    for k in (1..32).rev() {
        deck.swap(k, rng.gen_range(0..=k));
    }
    let hands = core::array::from_fn(|p| deck[p * 8..p * 8 + 8].iter().fold(0, |a, &c| a | card_to_bit(c)));
    let dealer = rng.gen_range(0..4u8);
    let mut state = GameState::new(dealer, hands);
    state.phase = Phase::Playing;
    state.contract = Contract { trump: rng.gen_range(0..4), value: 8, team: rng.gen_range(0..2), coinche: 0 };
    state.trick_lead = (dealer + 1) % 4;
    state.current_player = state.trick_lead;
    state.ruleset = house_coinche();
    state
}

fn tricks_done(state: &GameState) -> u8 {
    state.tricks_won[0] + state.tricks_won[1]
}

#[test]
fn no_illegal_move_is_played_on_10_000_house_deals() {
    let mut rng = StdRng::seed_from_u64(0x5EA4C_0001);
    let mut by_player = [0usize; 4];
    for deal in 0..10_000usize {
        let mut state = house_deal(&mut rng);
        while state.phase == Phase::Playing {
            let legal = legal_plays(&state);
            let kind = (deal + state.current_player as usize) % 4;
            let card = match kind {
                0 => rule_player::rule_play_action(&state),
                1 => rollout::heuristic_play_action(&state),
                2 => maxi::maxi_play_action(&state),
                // Le solveur, sur la seconde moitié de la donne : chaque carte qu'il explore
                // passe par l'assertion de sa boucle.
                _ if tricks_done(&state) >= 4 => solver::solve_best_card(&state),
                _ => rule_player::rule_play_action(&state),
            };
            assert_ne!(legal & card_to_bit(card), 0, "donne {deal} : coup illégal du joueur {kind}");
            by_player[kind] += 1;
            apply_play(&mut state, card);
        }
        assert_eq!(state.played_cards, ALL_CARDS);
    }
    assert!(by_player.iter().all(|&n| n > 50_000), "{by_player:?}");
}

/// Un joueur IS-DD complet (mondes uniformes et croyances heuristiques) à chaque siège.
#[test]
fn an_isdd_player_plays_legally_under_house_rules() {
    let mut rng = StdRng::seed_from_u64(0x5EA4C_0002);
    for deal in 0..40u64 {
        let mut state = house_deal(&mut rng);
        let config = || IsDdConfig { determinizations: 4, ..IsDdConfig::default() };
        let mut players: Vec<IsDdPlayer> =
            (0..4).map(|seat| IsDdPlayer::new(config(), seat, deal * 4 + u64::from(seat))).collect();
        for p in &mut players {
            p.init_deal(&state);
        }
        let ctx = MatchContext::new(state.dealer);
        while state.phase == Phase::Playing {
            let seat = state.current_player as usize;
            // Début de donne au joueur de règles : les résolutions complètes sont lentes en debug.
            let card = if tricks_done(&state) >= 3 {
                players[seat].decide(&state, &ctx).expect("IS-DD").action
            } else {
                rule_player::rule_play_action(&state)
            };
            assert_ne!(legal_plays(&state) & card_to_bit(card), 0, "donne {deal} : coup illégal d'IS-DD");
            for p in &mut players {
                p.observe(&state, seat as u8, card);
            }
            apply_play(&mut state, card);
        }
    }
}

/// TRU-05 : un joueur IS-DD complet joue légalement des contrats TA et SA à chaque siège, et
/// la donne garde ses 162 points. Les deux premiers plis sont joués au hasard (les joueurs
/// heuristiques ne connaissent pas encore TA/SA, et une résolution complète est lente en
/// debug).
#[test]
fn an_isdd_player_plays_all_trump_and_no_trump_deals() {
    use colver_core::state::{TRUMP_ALL, TRUMP_NONE};
    let mut rng = StdRng::seed_from_u64(0x5EA4C_0005);
    for deal in 0..40u64 {
        let mut state = house_deal(&mut rng);
        state.contract.trump = if deal % 2 == 0 { TRUMP_ALL } else { TRUMP_NONE };
        let config = || IsDdConfig { determinizations: 4, ..IsDdConfig::default() };
        let mut players: Vec<IsDdPlayer> =
            (0..4).map(|seat| IsDdPlayer::new(config(), seat, deal * 4 + u64::from(seat))).collect();
        for p in &mut players {
            p.init_deal(&state);
        }
        let ctx = MatchContext::new(state.dealer);
        while state.phase == Phase::Playing {
            let seat = state.current_player as usize;
            let legal = legal_plays(&state);
            let card = if tricks_done(&state) >= 2 {
                players[seat].decide(&state, &ctx).expect("IS-DD").action
            } else {
                select_nth_card(legal, rng.gen_range(0..legal.count_ones()))
            };
            assert_ne!(legal & card_to_bit(card), 0, "donne {deal} : coup illégal d'IS-DD");
            for p in &mut players {
                p.observe(&state, seat as u8, card);
            }
            apply_play(&mut state, card);
        }
        let total = u16::from(state.points[0]) + u16::from(state.points[1]);
        assert!(total == 162 || total == 252, "donne {deal} : {total}");
    }
}

/// TRU-07 : les joueurs heuristiques (règles, rollout, maxi) et le solveur jouent des donnes
/// TA et SA sans coup illégal ni panique (`Suit::from_u8(4)` est indéfini en release, et une
/// assertion en debug) ; la donne garde ses 32 cartes et ses 162 points (252 au capot).
#[test]
fn heuristic_players_play_all_trump_and_no_trump_deals() {
    use colver_core::state::{TRUMP_ALL, TRUMP_NONE};
    let mut rng = StdRng::seed_from_u64(0x5EA4C_0007);
    let mut by_player = [0usize; 4];
    for deal in 0..4_000usize {
        let mut state = house_deal(&mut rng);
        state.contract.trump = if deal % 2 == 0 { TRUMP_ALL } else { TRUMP_NONE };
        while state.phase == Phase::Playing {
            let legal = legal_plays(&state);
            let kind = (deal + state.current_player as usize) % 4;
            let card = match kind {
                0 => rule_player::rule_play_action(&state),
                1 => rollout::heuristic_play_action(&state),
                2 => maxi::maxi_play_action(&state),
                _ if tricks_done(&state) >= 4 => solver::solve_best_card(&state),
                _ => rule_player::rule_play_action(&state),
            };
            assert_ne!(legal & card_to_bit(card), 0, "donne {deal} : coup illégal du joueur {kind}");
            by_player[kind] += 1;
            apply_play(&mut state, card);
        }
        assert_eq!(state.played_cards, ALL_CARDS);
        let total = u16::from(state.points[0]) + u16::from(state.points[1]);
        assert!(total == 162 || total == 252, "donne {deal} : {total}");
    }
    assert!(by_player.iter().all(|&n| n > 20_000), "{by_player:?}");
}

/// TRU-07 : les heuristiques TA/SA jouent mieux que « la première carte légale ». Chaque
/// donne est jouée deux fois, camps échangés, pour retirer la chance des cartes : le camp du
/// joueur heuristique marque plus de la moitié des points.
#[test]
fn heuristic_players_beat_first_legal_in_all_trump_and_no_trump() {
    use colver_core::state::{TRUMP_ALL, TRUMP_NONE};
    type Pick = fn(&GameState) -> Card;
    let players: [(&str, Pick); 3] = [
        ("rule", rule_player::rule_play_action),
        ("heuristic", rollout::heuristic_play_action),
        ("maxi", maxi::maxi_play_action),
    ];
    for (name, pick) in players {
        for trump in [TRUMP_ALL, TRUMP_NONE] {
            let mut rng = StdRng::seed_from_u64(0x5EA4C_0008);
            let (mut mine, mut total) = (0u32, 0u32);
            for _ in 0..500 {
                let mut start = house_deal(&mut rng);
                start.contract.trump = trump;
                for smart_team in 0..2u8 {
                    let mut state = start;
                    while state.phase == Phase::Playing {
                        let card = if GameState::player_team(state.current_player) == smart_team {
                            pick(&state)
                        } else {
                            legal_plays(&state).trailing_zeros() as Card
                        };
                        apply_play(&mut state, card);
                    }
                    mine += u32::from(state.points[smart_team as usize]);
                    total += u32::from(state.points[0]) + u32::from(state.points[1]);
                }
            }
            let share = f64::from(mine) / f64::from(total);
            assert!(share > 0.6, "{name}, mode {trump} : {share:.3}");
        }
    }
}

/// TRU-07 : en TA et SA, les croyances heuristiques (inférences douces comprises) n'excluent
/// jamais une carte qu'un joueur détient, et les mondes qu'elles pondèrent sont compatibles
/// avec tout l'historique : en TA, qui a fourni sous la plus forte carte de la couleur
/// demandée ne reçoit rien de plus fort dans cette couleur.
#[test]
fn determinized_worlds_respect_all_trump_and_no_trump_history() {
    use colver_core::state::{TRUMP_ALL, TRUMP_NONE};
    let mut rng = StdRng::seed_from_u64(0x5EA4C_0009);
    let (mut ceilings, mut weighted) = (0usize, 0usize);
    for deal in 0..3_000 {
        let mut start = house_deal(&mut rng);
        start.contract.trump = if deal % 2 == 0 { TRUMP_ALL } else { TRUMP_NONE };
        let observer = rng.gen_range(0..4u8);
        let mut beliefs = CardBeliefs::new(&start, observer);
        let mut state = start;
        let mut history = Vec::new();
        let stop = rng.gen_range(8..28);
        for _ in 0..stop {
            let legal = legal_plays(&state);
            let card = select_nth_card(legal, rng.gen_range(0..legal.count_ones()));
            let player = state.current_player;
            let d = play_deduction(&state, card);
            assert!(d.lead_ceiling.is_none() || start.contract.trump == TRUMP_ALL);
            if d.lead_ceiling.is_some() && player != observer {
                ceilings += 1;
            }
            beliefs.record_action(&state, player, card);
            history.push((player, card));
            apply_play(&mut state, card);
        }
        if state.phase != Phase::Playing {
            continue;
        }
        for p in (0..4).filter(|&p| p != observer as usize) {
            for card in CardIter(state.hands[p]) {
                assert!(beliefs.raw_weights()[p][card as usize] > 0.0, "carte {card} exclue à tort chez {p} : {history:?}");
            }
        }
        for _ in 0..4 {
            if let Some(w) = determinize_weighted(&state, observer, &beliefs.normalized_weights(), &mut rng) {
                assert!(compatible(&start, &history, &w.hands), "monde pondéré incompatible : {history:?}");
                weighted += 1;
            }
        }
    }
    assert!(ceilings > 1_000 && weighted > 5_000, "{ceilings} {weighted}");
}

/// Un monde est compatible avec l'historique si, en rendant à chacun les cartes qu'il a jouées
/// depuis le début, chaque coup joué était légal.
fn compatible(start: &GameState, history: &[(u8, Card)], world: &[CardSet; 4]) -> bool {
    let mut replay = *start;
    replay.hands = *world;
    for &(p, c) in history {
        replay.hands[p as usize] |= card_to_bit(c);
    }
    replay.voids = [0; 4];
    history.iter().all(|&(p, c)| {
        let ok = replay.current_player == p && legal_plays(&replay) & card_to_bit(c) != 0;
        apply_play(&mut replay, c);
        ok
    })
}

/// La déterminisation ne tire que des mondes compatibles avec la sous-coupe obligatoire :
/// qui a défaussé alors que son partenaire n'était pas maître ne reçoit aucun atout. Les mondes
/// pondérés par les croyances heuristiques sont même compatibles avec tout l'historique
/// (plafonds d'atout compris).
#[test]
fn determinized_worlds_respect_mandatory_undertrump() {
    let mut rng = StdRng::seed_from_u64(0x5EA4C_0003);
    let (mut undertrump_voids, mut weighted) = (0usize, 0usize);
    for _ in 0..3_000 {
        let start = house_deal(&mut rng);
        let trump = start.contract.trump;
        let observer = rng.gen_range(0..4u8);
        let mut beliefs = CardBeliefs::new(&start, observer);
        let mut state = start;
        let mut history = Vec::new();
        // Vides d'atout appris par la sous-coupe obligatoire seule (absents sous upstream_legacy).
        let mut no_trump = [false; 4];
        let stop = rng.gen_range(8..28);
        for _ in 0..stop {
            let legal = legal_plays(&state);
            let card = select_nth_card(legal, rng.gen_range(0..legal.count_ones()));
            let player = state.current_player;
            let d = play_deduction(&state, card);
            let legacy = play_deduction(&GameState { ruleset: RulesetId::UPSTREAM_LEGACY, ..state }, card);
            if d.voids & !legacy.voids & (1 << trump) != 0 && player != observer {
                no_trump[player as usize] = true;
            }
            beliefs.record_action(&state, player, card);
            history.push((player, card));
            apply_play(&mut state, card);
        }
        if state.phase != Phase::Playing {
            continue;
        }
        for _ in 0..4 {
            // Le tirage glouton échoue parfois sans backtracking (≈ 17 % des tirages sous
            // upstream_legacy, ≈ 20 % sous tes règles, mesuré pour SRCH-01) : limite existante.
            if let Some(w) = determinize_greedy(&state, observer, &mut rng) {
                for p in 0..4 {
                    if no_trump[p] {
                        assert_eq!(w.hands[p] & SUIT_MASK[trump as usize], 0, "atout donné à qui n'a pas sous-coupé");
                        undertrump_voids += 1;
                    }
                }
            }
            if let Some(w) = determinize_weighted(&state, observer, &beliefs.normalized_weights(), &mut rng) {
                assert!(compatible(&start, &history, &w.hands), "monde pondéré incompatible : {history:?}");
                weighted += 1;
            }
        }
    }
    assert!(undertrump_voids > 150 && weighted > 5_000, "{undertrump_voids} {weighted}");
}

/// Le cas que seule ta règle révèle et que les donnes aléatoires montrent trop rarement :
/// Nord coupe le cœur au 10♠, Sud (sans cœur) coupe sous lui au 7♠. Sous tes règles, qui coupe
/// sous son partenaire maître doit monter s'il le peut : Sud n'a ni 9♠, ni V♠, ni A♠. Sous
/// `upstream_legacy`, tout était permis et rien n'est appris. Vérifié pour les trois copies
/// de la logique de jeu (croyances de la recherche, `BeliefState`, contraintes d'entraînement).
#[test]
fn undertrumping_a_master_partner_reveals_no_higher_trump_only_under_house_rules() {
    use colver_core::belief_state::BeliefState;
    use colver_core::game_replay::TrumpCeilingTracker;
    let hand = |cards: &[Card]| cards.iter().fold(0, |a, &c| a | card_to_bit(c));
    let hands = [
        hand(&[6, 4, 22, 23, 24, 25, 26, 27]), // Nord : 10♠ D♠, ♦, ♣
        hand(&[9, 10, 11, 12, 28, 29, 30, 31]), // Est (l'observateur) : ♥, ♣
        hand(&[0, 1, 16, 17, 18, 19, 20, 21]),  // Sud : 7♠ 8♠, ♦
        hand(&[15, 13, 14, 8, 2, 3, 5, 7]),     // Ouest : ♥, 9♠ V♠ R♠ A♠
    ];
    let higher = [2u8, 3, 7]; // 9♠ V♠ A♠, plus forts que le 10♠
    for mine in [false, true] {
        let mut state = GameState::new(2, hands); // donneur Sud : Ouest entame
        state.phase = Phase::Playing;
        state.contract = Contract { trump: 0, value: 8, team: 0, coinche: 0 };
        state.trick_lead = 3;
        state.current_player = 3;
        if mine {
            state.ruleset = house_coinche();
        }
        let observer = 1;
        let mut beliefs = CardBeliefs::new(&state, observer);
        let mut belief_state = BeliefState::new(observer, hands[observer as usize]);
        let mut tracker = TrumpCeilingTracker::new();
        for card in [15, 6, 9, 0] {
            // A♥, 10♠ (Nord coupe, maître), 8♥, 7♠ (Sud coupe sous son partenaire)
            assert_ne!(legal_plays(&state) & card_to_bit(card), 0);
            let player = state.current_player;
            beliefs.record_action(&state, player, card);
            belief_state.record_play(player, card, &state);
            tracker.record_play(&state, player, card);
            apply_play(&mut state, card);
        }
        let hard = tracker.compute_hard_constraints(&state, observer); // Sud = premier siège
        for c in higher {
            let excluded = [
                beliefs.raw_weights()[2][c as usize] == 0.0,
                belief_state.soft_weights[2][c as usize] == 0.0,
                hard[c as usize] == 1.0,
            ];
            assert_eq!(excluded, [mine; 3], "carte {c}, tes règles : {mine}");
        }
        // Les atouts plus faibles que le 10♠ restent possibles chez Sud dans les deux cas.
        assert!(beliefs.raw_weights()[2][5] > 0.0, "R♠, tes règles : {mine}");
    }
}

/// Les mondes playgen viennent d'un modèle entraîné sous `upstream_legacy` : refusés sous tes
/// règles, plutôt que des mondes qui ignorent la sous-coupe obligatoire.
#[test]
fn playgen_worlds_are_refused_under_house_rules() {
    use colver_core::playgen::infer::playgen_supports;
    let mut rng = StdRng::seed_from_u64(1);
    let mine = house_deal(&mut rng);
    assert!(!playgen_supports(&mine));
    assert!(playgen_supports(&GameState { ruleset: RulesetId::UPSTREAM_LEGACY, ..mine }));
}

// ── CON-01 : house_contree ──

/// `house_contree` avec ses options par défaut (générale, ni annonces ni TA/SA).
fn house_contree() -> RulesetId {
    let id = RulesetId::from_raw(20);
    let rules = id.rules().expect("règles connues");
    assert_eq!((rules.legality, rules.scoring), (LegalityPolicy::House, ScoringPolicy::Contree));
    id
}

/// Une donne de contrée en phase de jeu : contrat en points, capot ou générale, contré ou
/// non (jamais la générale, ARB-10), preneur et atout tirés au hasard.
fn contree_deal(rng: &mut StdRng) -> GameState {
    let mut state = house_deal(rng);
    state.ruleset = house_contree();
    let value = match rng.gen_range(0..10) {
        0 => 25,
        1 => GENERALE_VALUE,
        _ => rng.gen_range(8..=16),
    };
    let declarer = rng.gen_range(0..4u8);
    let coinche = if value == GENERALE_VALUE { 0 } else { rng.gen_range(0..3) };
    state.contract = Contract { trump: rng.gen_range(0..4), value, team: declarer % 2, coinche };
    state.last_bidder = declarer;
    state.trick_lead = state.first_trick_leader();
    state.current_player = state.trick_lead;
    state
}

/// Des milliers de donnes de contrée jouées par les joueurs heuristiques puis marquées : le
/// score de l'état est celui de `score_deal(Contree)`, jamais négatif, et la prime du dernier
/// pli apparaît sur les huit plis du camp preneur.
#[test]
fn contree_deals_are_played_and_scored() {
    let mut rng = StdRng::seed_from_u64(0xC0_0001);
    let (mut made, mut fell, mut swept) = (0, 0, 0);
    for deal in 0..3000 {
        let mut state = contree_deal(&mut rng);
        while state.phase == Phase::Playing {
            let card = if (deal + state.current_player as usize) % 2 == 0 {
                rule_player::rule_play_action(&state)
            } else {
                maxi::maxi_play_action(&state)
            };
            assert_ne!(legal_plays(&state) & card_to_bit(card), 0, "donne {deal} : coup illégal");
            apply_play(&mut state, card);
        }
        let b = state.deal_breakdown().expect("contrée marquée");
        assert_eq!(b, score_deal(ScoringPolicy::Contree, &DealOutcome::from_state(&state)).unwrap());
        assert_eq!(compute_deal_score(&state).scores, b.credited);
        assert!(b.credited.iter().all(|&x| x >= 0) && b.credited[0] + b.credited[1] >= 162, "{b:?}");
        let taker = state.contract.team as usize;
        if b.made {
            made += 1;
        } else {
            fell += 1;
            assert_eq!(b.credited[taker], b.belote[taker], "chute : T = B_T");
        }
        if b.capot_bonus[taker] > 0 {
            swept += 1;
            assert!(b.credited[taker] >= 252, "{b:?}");
        }
    }
    assert!(made > 300 && fell > 300 && swept > 20, "{made} {fell} {swept}");
}

/// Un joueur IS-DD complet joue des donnes de contrée à chaque siège : ses feuilles passent
/// par le barème contrée.
#[test]
fn an_isdd_player_plays_contree_deals() {
    let mut rng = StdRng::seed_from_u64(0xC0_0002);
    for deal in 0..20u64 {
        let mut state = contree_deal(&mut rng);
        let config = || IsDdConfig { determinizations: 4, ..IsDdConfig::default() };
        let mut players: Vec<IsDdPlayer> =
            (0..4).map(|seat| IsDdPlayer::new(config(), seat, deal * 4 + u64::from(seat))).collect();
        for p in &mut players {
            p.init_deal(&state);
        }
        let ctx = MatchContext::new(state.dealer);
        while state.phase == Phase::Playing {
            let seat = state.current_player as usize;
            let card = if tricks_done(&state) >= 3 {
                players[seat].decide(&state, &ctx).expect("IS-DD").action
            } else {
                rule_player::rule_play_action(&state)
            };
            assert_ne!(legal_plays(&state) & card_to_bit(card), 0, "donne {deal} : coup illégal d'IS-DD");
            for p in &mut players {
                p.observe(&state, seat as u8, card);
            }
            apply_play(&mut state, card);
        }
        state.deal_breakdown().expect("contrée marquée");
    }
}
