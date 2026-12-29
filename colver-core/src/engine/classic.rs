//! Belote classique (CLA-01, `house-rules.md` §2) : donne partielle, retourne, prise en
//! deux tours, donne complémentaire.
//!
//! - Cinq cartes chacun, puis une **retourne** publique. Les onze cartes restantes forment
//!   le talon, caché de tous.
//! - Premier tour, depuis le joueur après le donneur : prendre la couleur de la retourne
//!   ([`TAKE`]) ou passer. Second tour, si tous ont passé : choisir une autre couleur
//!   ([`CHOOSE_TRUMP`] + couleur) ou passer. Huit passes : la donne est annulée (phase
//!   `Done`, contrat de valeur 0, comme quatre passes en coinche).
//! - Le premier qui prend clôt la prise. Il reçoit la retourne et deux cartes, les trois
//!   autres trois cartes chacun, puis le jeu commence à gauche du donneur.
//!
//! Le talon n'est pas stocké carte par carte : c'est ce qui n'est dans aucune main, hors
//! retourne. Seul son **ordre** est gardé, par son rang de permutation (code de Lehmer,
//! 11! < 2²⁶), avec la retourne, dans les quatre octets de `GameState::turn_up` : bits
//! 0–25 le rang, 26–30 la retourne, 31 « retourne présente ». Le rang dit qui recevra
//! quoi : il est effacé des observations ([`mask_turn_up`]) et de l'état dès la donne
//! complémentaire faite.

use core::fmt;

use crate::card::*;
use crate::ruleset::{DealPolicy, RulesetId};
use crate::state::*;

/// Passer, aux deux tours.
pub const TAKE_PASS: u8 = 0;
/// Prendre la couleur de la retourne (premier tour).
pub const TAKE: u8 = 1;
/// Choisir l'atout `CHOOSE_TRUMP + couleur`, autre que celle de la retourne (second tour).
pub const CHOOSE_TRUMP: u8 = 2;
/// Taille de l'espace d'actions de la prise.
pub const NUM_TAKE_ACTIONS: usize = 6;

/// `Contract::value` d'une prise classique : pas de valeur annoncée. 0 reste la donne
/// annulée ; 8–16, 25 et 50 sont les contrats des autres profils.
pub const TAKE_VALUE: u8 = 1;

/// Cartes de la donne partielle, par siège.
pub const FIRST_DEAL: usize = 5;
/// Cartes du talon, retourne non comprise.
pub const TALON: usize = 11;

const RANK_BITS: u32 = 26;
const RANK_MASK: u32 = (1 << RANK_BITS) - 1;
const PRESENT: u32 = 1 << 31;
/// 11!, nombre d'ordres du talon.
const ORDERS: u32 = 39_916_800;
const _: () = assert!(ORDERS <= RANK_MASK + 1);

/// Action de prise refusée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IllegalTake {
    /// L'état n'est pas en phase de prise.
    NotTaking,
    /// Action hors du masque de ce tour.
    Illegal(u8),
}

impl fmt::Display for IllegalTake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IllegalTake::NotTaking => write!(f, "pas de prise en cours"),
            IllegalTake::Illegal(a) => write!(f, "action de prise {a} illégale à ce tour"),
        }
    }
}

impl std::error::Error for IllegalTake {}

impl GameState {
    /// La retourne de la classique, publique : sur la table pendant la prise, puis dans
    /// la main du preneur. `None` hors classique.
    #[inline]
    pub fn turned_card(&self) -> Option<Card> {
        (self.turn_up & PRESENT != 0).then(|| ((self.turn_up >> RANK_BITS) & 31) as Card)
    }

    /// Second tour de prise (après quatre passes) ?
    #[inline]
    pub fn second_taking_round(&self) -> bool {
        self.phase == Phase::Taking && self.consecutive_passes >= 4
    }
}

impl Contract {
    /// Prise classique (CLA-01) : atout choisi, sans valeur annoncée.
    #[inline]
    pub fn is_take(&self) -> bool {
        self.value == TAKE_VALUE
    }
}

/// Donne partielle depuis un paquet mélangé : cartes `5s` à `5s + 4` au siège `s`, la
/// 21e en retourne, les onze dernières en talon, dans cet ordre. Même paquet, même donne.
///
/// # Panics
/// Si `deck` n'est pas une permutation des 32 cartes, ou si les règles ne donnent pas
/// à la retourne.
pub fn deal_turn_up(dealer: u8, deck: &[Card; NUM_CARDS], ruleset: RulesetId) -> GameState {
    let rules = ruleset.rules().expect("règles connues");
    assert_eq!(rules.deal, DealPolicy::TurnUp, "ces règles ne donnent pas à la retourne");
    assert_eq!(deck.iter().fold(0, |a, &c| a | card_to_bit(c)), ALL_CARDS, "paquet incomplet");
    let hands = core::array::from_fn(|s| deck[s * FIRST_DEAL..(s + 1) * FIRST_DEAL].iter().fold(0, |a, &c| a | card_to_bit(c)));
    let turned = deck[4 * FIRST_DEAL];
    let talon: &[Card; TALON] = deck[4 * FIRST_DEAL + 1..].try_into().unwrap();
    let mut state = GameState::new(dealer, hands);
    state.ruleset = ruleset;
    state.phase = Phase::Taking;
    state.turn_up = PRESENT | (u32::from(turned) << RANK_BITS) | order_rank(talon);
    state
}

/// [`deal_turn_up`] d'un paquet mélangé par `rng`.
#[cfg(feature = "rand")]
pub fn deal_random_turn_up(dealer: u8, ruleset: RulesetId, rng: &mut impl rand::Rng) -> GameState {
    use rand::seq::SliceRandom;
    let mut deck: [Card; NUM_CARDS] = core::array::from_fn(|i| i as Card);
    deck.shuffle(rng);
    deal_turn_up(dealer, &deck, ruleset)
}

/// Cartes du talon (ni distribuées ni retournées), pendant la prise ; 0 ensuite.
pub fn talon(state: &GameState) -> CardSet {
    match (state.phase, state.turned_card()) {
        (Phase::Taking, Some(turned)) => {
            let dealt = state.hands.iter().fold(card_to_bit(turned), |a, &h| a | h);
            ALL_CARDS & !dealt
        }
        _ => 0,
    }
}

/// Actions de prise légales du joueur courant, bit `a` pour l'action `a` ; 0 hors prise.
pub fn legal_takes(state: &GameState) -> u8 {
    let Some(turned) = state.turned_card().filter(|_| state.phase == Phase::Taking) else {
        return 0;
    };
    if state.second_taking_round() {
        let others = (0..4u8).filter(|&s| s != card_suit_u8(turned));
        others.fold(1 << TAKE_PASS, |m, s| m | 1 << (CHOOSE_TRUMP + s))
    } else {
        1 << TAKE_PASS | 1 << TAKE
    }
}

/// Applique une action de prise. Une action refusée ne change rien.
pub fn apply_take(state: &mut GameState, action: u8) -> Result<(), IllegalTake> {
    if state.phase != Phase::Taking {
        return Err(IllegalTake::NotTaking);
    }
    if action as usize >= NUM_TAKE_ACTIONS || legal_takes(state) & 1 << action == 0 {
        return Err(IllegalTake::Illegal(action));
    }
    let taker = state.current_player;
    match action {
        TAKE_PASS => {
            state.consecutive_passes += 1;
            if state.consecutive_passes == 8 {
                // Donne annulée : contrat de valeur 0, aucun score (§2).
                state.phase = Phase::Done;
            } else {
                state.current_player = (taker + 1) % 4;
            }
        }
        TAKE => complete_deal(state, taker, card_suit_u8(state.turned_card().unwrap())),
        _ => complete_deal(state, taker, action - CHOOSE_TRUMP),
    }
    Ok(())
}

/// Donne complémentaire, puis le jeu : la retourne et deux cartes au preneur, trois aux
/// autres, dans l'ordre du talon en partant du joueur après le donneur. Le rang du talon
/// est effacé : il dirait qui a reçu quoi.
fn complete_deal(state: &mut GameState, taker: u8, trump: u8) {
    let turned = state.turned_card().unwrap();
    let order = talon_order(talon(state), state.turn_up & RANK_MASK);
    let mut next = order.iter();
    state.hands[taker as usize] |= card_to_bit(turned);
    for k in 1..=4 {
        let seat = (state.dealer + k) % 4;
        let n = if seat == taker { 2 } else { 3 };
        for &c in next.by_ref().take(n) {
            state.hands[seat as usize] |= card_to_bit(c);
        }
    }
    debug_assert!(state.hands.iter().all(|h| h.count_ones() == 8));
    state.turn_up &= !RANK_MASK;
    state.contract = Contract {
        trump,
        value: TAKE_VALUE,
        team: GameState::player_team(taker),
        coinche: 0,
    };
    state.last_bidder = taker;
    state.last_bid_value = TAKE_VALUE;
    state.last_bid_suit = trump;
    state.phase = Phase::Playing;
    state.trick_lead = state.first_trick_leader();
    state.current_player = state.trick_lead;
}

/// Retourne et talon, dans l'ordre de la donne complémentaire, d'une donne partielle
/// (mains de cinq cartes, `turn_up` de la donne) : ce que garde un snapshot de confiance
/// pour la refaire par [`deal_turn_up`]. `None` hors classique ou si les deux ne
/// s'accordent pas.
pub fn turn_up_cards(hands: &[CardSet; 4], turn_up: u32) -> Option<(Card, [Card; TALON])> {
    if turn_up & PRESENT == 0 || turn_up & RANK_MASK >= ORDERS {
        return None;
    }
    let turned = ((turn_up >> RANK_BITS) & 31) as Card;
    let set = ALL_CARDS & !hands.iter().fold(card_to_bit(turned), |a, &h| a | h);
    (set.count_ones() as usize == TALON).then(|| (turned, talon_order(set, turn_up & RANK_MASK)))
}

/// L'observation d'un siège ne garde de `turn_up` que la retourne, publique : jamais le
/// rang du talon.
#[inline]
pub fn mask_turn_up(view: &mut GameState) {
    view.turn_up &= !RANK_MASK;
}

/// Carte connue de tous dans une main : la retourne chez le preneur, tant qu'il ne l'a
/// pas jouée.
pub fn public_card(state: &GameState) -> Option<(u8, Card)> {
    let turned = state.turned_card()?;
    let taker = state.last_bidder;
    (state.contract.is_take() && state.hands[taker as usize] & card_to_bit(turned) != 0).then_some((taker, turned))
}

/// Faits publics de la classique pour la déterminisation et les croyances (CLA-03) : la
/// retourne est chez le preneur, et chez personne d'autre, tant qu'il ne l'a pas jouée.
pub fn revealed_facts(state: &GameState, held: &mut [CardSet; 4], banned: &mut [CardSet; 4]) {
    if let Some((taker, card)) = public_card(state) {
        let bit = card_to_bit(card);
        held[taker as usize] |= bit;
        for other in (0..4).filter(|&o| o != taker as usize) {
            banned[other] |= bit;
        }
    }
}

/// Rang de l'ordre `order` parmi les ordres de ses cartes (code de Lehmer, cartes
/// comparées par indice).
fn order_rank(order: &[Card; TALON]) -> u32 {
    let mut rank = 0u32;
    for (i, &c) in order.iter().enumerate() {
        let smaller_after = order[i + 1..].iter().filter(|&&d| d < c).count() as u32;
        rank = rank * (TALON - i) as u32 + smaller_after;
    }
    rank
}

/// Ordre des cartes de `set` (onze cartes) qui a le rang `rank`.
fn talon_order(set: CardSet, rank: u32) -> [Card; TALON] {
    debug_assert_eq!(set.count_ones() as usize, TALON);
    debug_assert!(rank < ORDERS);
    let mut left: Vec<Card> = CardIter(set).collect();
    let mut digits = [0usize; TALON];
    let mut r = rank;
    for i in (0..TALON).rev() {
        let base = (TALON - i) as u32;
        digits[i] = (r % base) as usize;
        r /= base;
    }
    core::array::from_fn(|i| left.remove(digits[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bid_schema::{step_v2, IllegalAction};
    use crate::ruleset::{Options, Profile, Ruleset};
    use rand::{rngs::StdRng, Rng, SeedableRng};

    fn classic(announcements: bool) -> RulesetId {
        let profile = if announcements { Profile::HouseClassicAnnouncements } else { Profile::HouseClassic };
        Ruleset::check(profile, Options::defaults(profile)).unwrap().id()
    }

    fn deck(rng: &mut StdRng) -> [Card; NUM_CARDS] {
        use rand::seq::SliceRandom;
        let mut deck: [Card; NUM_CARDS] = core::array::from_fn(|i| i as Card);
        deck.shuffle(rng);
        deck
    }

    #[test]
    fn talon_orders_round_trip() {
        let mut rng = StdRng::seed_from_u64(0xC1A_0001);
        for _ in 0..2000 {
            let d = deck(&mut rng);
            let order: [Card; TALON] = d[..TALON].try_into().unwrap();
            let rank = order_rank(&order);
            assert!(rank < ORDERS);
            let set = order.iter().fold(0, |a, &c| a | card_to_bit(c));
            assert_eq!(talon_order(set, rank), order);
        }
        let sorted: [Card; TALON] = core::array::from_fn(|i| i as Card);
        assert_eq!(order_rank(&sorted), 0);
        let reversed: [Card; TALON] = core::array::from_fn(|i| (TALON - 1 - i) as Card);
        assert_eq!(order_rank(&reversed), ORDERS - 1);
    }

    /// T01 : donne partielle puis complémentaire. 32 cartes uniques, conservées entre les
    /// mains, la retourne et le talon ; huit cartes par siège après le complément ; même
    /// paquet, même donne.
    #[test]
    fn t01_partial_deal_then_complement() {
        let mut rng = StdRng::seed_from_u64(0xC1A_0002);
        for round in 0..400 {
            let d = deck(&mut rng);
            let dealer = (round % 4) as u8;
            let s = deal_turn_up(dealer, &d, classic(false));
            assert_eq!(s, deal_turn_up(dealer, &d, classic(false)), "même paquet, même donne");
            assert_eq!(s.phase, Phase::Taking);
            assert_eq!(s.current_player, (dealer + 1) % 4);
            assert!(s.hands.iter().all(|h| h.count_ones() == 5));
            let turned = s.turned_card().unwrap();
            assert_eq!(turned, d[20]);
            let t = talon(&s);
            assert_eq!(t.count_ones(), 11);
            let hands = s.hands.iter().fold(0, |a, &h| a | h);
            assert_eq!(hands.count_ones(), 20);
            assert_eq!(hands | t | card_to_bit(turned), ALL_CARDS);
            assert_eq!(hands & (t | card_to_bit(turned)), 0);

            // Chaque preneur possible, au premier ou au second tour.
            for taker_offset in 0..8u8 {
                let mut s = s;
                for _ in 0..taker_offset {
                    apply_take(&mut s, TAKE_PASS).unwrap();
                }
                let taker = s.current_player;
                let trump = if taker_offset < 4 {
                    apply_take(&mut s, TAKE).unwrap();
                    card_suit_u8(turned)
                } else {
                    let other = (card_suit_u8(turned) + 1 + taker_offset % 3) % 4;
                    apply_take(&mut s, CHOOSE_TRUMP + other).unwrap();
                    other
                };
                assert_eq!(s.phase, Phase::Playing);
                assert!(s.hands.iter().all(|h| h.count_ones() == 8), "{taker_offset}");
                assert_eq!(s.hands.iter().fold(0, |a, &h| a | h), ALL_CARDS);
                assert_ne!(s.hands[taker as usize] & card_to_bit(turned), 0, "la retourne au preneur");
                assert_eq!(s.contract, Contract { trump, value: TAKE_VALUE, team: taker % 2, coinche: 0 });
                assert!(s.contract.is_take());
                assert_eq!((s.last_bidder, s.trick_lead, s.current_player), (taker, (dealer + 1) % 4, (dealer + 1) % 4));
                assert_eq!(s.turned_card(), Some(turned), "la retourne reste publique");
                assert_eq!(s.turn_up & RANK_MASK, 0, "le rang du talon est effacé");
                assert_eq!(talon(&s), 0);
            }
        }
    }

    /// T10 : les deux tours et tout le monde passe. Masques de chaque tour, annulation après
    /// huit passes, actions refusées sans effet.
    #[test]
    fn t10_two_rounds_and_everybody_passes() {
        let mut rng = StdRng::seed_from_u64(0xC1A_0003);
        let mut s = deal_turn_up(3, &deck(&mut rng), classic(false));
        let turned_suit = card_suit_u8(s.turned_card().unwrap());
        let first_round: u8 = 1 << TAKE_PASS | 1 << TAKE;
        let second_round: u8 = (0..4).filter(|&c| c != turned_suit).fold(1 << TAKE_PASS, |m, c| m | 1 << (CHOOSE_TRUMP + c));
        for k in 0..8u8 {
            assert_eq!(s.current_player, k % 4, "parole à gauche du donneur, sens horaire");
            assert_eq!(s.legal_actions(), u64::from(if k < 4 { first_round } else { second_round }), "passe {k}");
            assert_eq!(s.second_taking_round(), k >= 4);
            // Refusé, sans effet : l'action de l'autre tour, la couleur de la retourne au
            // second, une action hors espace.
            let before = s;
            let refused = if k < 4 { CHOOSE_TRUMP } else { TAKE };
            assert_eq!(apply_take(&mut s, refused), Err(IllegalTake::Illegal(refused)));
            assert_eq!(apply_take(&mut s, CHOOSE_TRUMP + turned_suit), Err(IllegalTake::Illegal(CHOOSE_TRUMP + turned_suit)));
            assert_eq!(apply_take(&mut s, 6), Err(IllegalTake::Illegal(6)));
            assert_eq!(step_v2(&mut s, refused), Err(IllegalAction::Take(IllegalTake::Illegal(refused))));
            assert_eq!(s, before);
            step_v2(&mut s, TAKE_PASS).unwrap();
        }
        assert_eq!(s.phase, Phase::Done);
        assert_eq!(s.contract.value, 0, "donne annulée");
        assert!(s.hands.iter().all(|h| h.count_ones() == 5), "pas de donne complémentaire");
        assert_eq!(s.legal_actions(), 0);
        assert_eq!(apply_take(&mut s, TAKE_PASS), Err(IllegalTake::NotTaking));
    }

    /// Visibilité avant la prise : l'observation d'un siège ne dépend ni de l'ordre du
    /// talon ni du partage des cartes qu'il ne voit pas ; elle montre sa main et la retourne.
    #[test]
    fn observations_before_the_take_hide_the_talon() {
        use crate::agent::masked_view;
        let mut rng = StdRng::seed_from_u64(0xC1A_0004);
        for _ in 0..300 {
            let d = deck(&mut rng);
            let viewer = rng.gen_range(0..4u8);
            let s = deal_turn_up(0, &d, classic(false));
            // Autre talon (ordre), autres mains adverses (même ensemble) : même vue.
            let mut other = d;
            other[21..].reverse();
            let others: Vec<usize> = (0..4).filter(|&p| p != viewer as usize).collect();
            let (a, b) = (others[0] * 5, others[1] * 5);
            other.swap(a, b);
            let s2 = deal_turn_up(0, &other, classic(false));
            let view = masked_view(&s, viewer, None);
            assert_eq!(view, masked_view(&s2, viewer, None));
            assert_eq!(view.hands[viewer as usize], s.hands[viewer as usize]);
            assert_eq!(view.turned_card(), s.turned_card());
            assert_eq!(view.turn_up & RANK_MASK, 0);
            let seen = view.hands.iter().fold(0, |a, &h| a | h);
            assert_eq!(seen & talon(&s), 0, "aucune carte du talon dans la vue");
        }
    }

    /// Visibilité après la prise : la retourne reste chez le preneur dans toutes les vues,
    /// jusqu'à ce qu'il la joue.
    #[test]
    fn observations_after_the_take_keep_the_turned_card_with_the_taker() {
        use crate::agent::masked_view;
        use crate::play::{apply_play, legal_plays};
        let mut rng = StdRng::seed_from_u64(0xC1A_0005);
        for _ in 0..300 {
            let mut s = deal_random_turn_up(rng.gen_range(0..4), classic(false), &mut rng);
            for _ in 0..rng.gen_range(0..4) {
                apply_take(&mut s, TAKE_PASS).unwrap();
            }
            apply_take(&mut s, TAKE).unwrap();
            let taker = s.last_bidder as usize;
            let turned = card_to_bit(s.turned_card().unwrap());
            while s.phase == Phase::Playing {
                for viewer in 0..4u8 {
                    let view = masked_view(&s, viewer, None);
                    assert_eq!(view.hands[taker] & turned, s.hands[taker] & turned, "vue de {viewer}");
                    assert_eq!(view.hands.map(|h| h.count_ones()), s.hands.map(|h| h.count_ones()));
                }
                let legal: Vec<Card> = CardIter(legal_plays(&s)).collect();
                apply_play(&mut s, legal[rng.gen_range(0..legal.len())]);
            }
        }
    }

    /// Donnes classiques jouées au hasard jusqu'au bout, avec et sans annonces : 32 cartes
    /// conservées, huit plis, 162 points, masque jamais vide hors fin de donne ; chacune
    /// marquée (CLA-02).
    #[test]
    fn random_classic_deals_conserve_the_cards() {
        use crate::announce::default_declaration;
        let mut rng = StdRng::seed_from_u64(0xC1A_0006);
        let (mut played, mut voided, mut made) = (0, 0, 0);
        for deal in 0..3000u32 {
            let ruleset = classic(deal % 2 == 1);
            let mut s = deal_random_turn_up((deal % 4) as u8, ruleset, &mut rng);
            while !s.is_terminal() {
                if s.awaiting_declaration() {
                    let action = default_declaration(&s);
                    step_v2(&mut s, action).unwrap();
                    continue;
                }
                let legal = s.legal_actions();
                assert_ne!(legal, 0, "donne {deal} : masque vide");
                // Passe deux fois sur trois pendant la prise, pour voir les deux tours.
                let options: Vec<u8> = (0..64).filter(|a| legal & 1 << a != 0).collect();
                let action = if s.phase == Phase::Taking && rng.gen_range(0..3) > 0 {
                    TAKE_PASS
                } else {
                    options[rng.gen_range(0..options.len())]
                };
                step_v2(&mut s, action).unwrap();
            }
            if s.contract.value == 0 {
                voided += 1;
                continue;
            }
            played += 1;
            assert_eq!(s.played_cards, ALL_CARDS);
            assert_eq!(s.tricks_won[0] + s.tricks_won[1], 8);
            let capot = s.tricks_won.contains(&8);
            assert_eq!(u16::from(s.points[0]) + u16::from(s.points[1]), if capot { 252 } else { 162 });
            // Marquée par le barème classique (CLA-02) : réussite si P_T ≥ 82.
            let b = s.deal_breakdown().expect("donne classique marquée");
            let taker = s.contract.team as usize;
            assert_eq!(b.made, b.trick_points[taker] >= 82, "{b:?}");
            assert!(b.credited.iter().all(|&x| x >= 0) && b.credited[0] + b.credited[1] >= 162, "{b:?}");
            made += usize::from(b.made);
        }
        assert!(played > 2000 && voided > 20 && made > 500 && made < played, "{played} {voided} {made}");
    }

    /// CLA-03 : les mondes tirés après la prise, vus d'un autre siège, mettent la retourne
    /// chez le preneur tant qu'il ne l'a pas jouée ; un monde qui la place ailleurs est rejeté.
    #[test]
    fn sampled_worlds_keep_the_turned_card_with_the_taker() {
        use crate::agent::masked_view;
        use crate::play::{apply_play, legal_plays};
        use crate::search::determinize::{determinize, determinize_greedy, determinize_weighted};
        use crate::worlds::{retain_valid, UniformWorldSource, WorldSource};
        let mut rng = StdRng::seed_from_u64(0xC1A_0302);
        let weights = [[1.0f32; 32]; 4];
        let mut checked = 0;
        for _ in 0..60 {
            let mut s = deal_random_turn_up(rng.gen_range(0..4), classic(false), &mut rng);
            apply_take(&mut s, TAKE).unwrap();
            let taker = s.last_bidder;
            let turned = card_to_bit(s.turned_card().unwrap());
            // Quelques cartes jouées, en gardant la retourne en main.
            for _ in 0..rng.gen_range(0..6) {
                let legal = legal_plays(&s) & !turned;
                if legal == 0 {
                    break;
                }
                let options: Vec<Card> = CardIter(legal).collect();
                apply_play(&mut s, options[rng.gen_range(0..options.len())]);
            }
            let viewer = (taker + 1 + rng.gen_range(0..3)) % 4;
            if s.current_player == taker && s.hands[taker as usize] == turned {
                continue;
            }
            let view = masked_view(&s, viewer, None);
            let respects = |hands: &[CardSet; 4]| hands[taker as usize] & turned != 0;
            for _ in 0..20 {
                for world in [
                    determinize(&view, viewer, &mut rng),
                    determinize_greedy(&view, viewer, &mut rng),
                    determinize_weighted(&view, viewer, &weights, &mut rng),
                ] {
                    // `determinize` tire par rejet (100 essais) et peut ne rien rendre
                    // quand un vide connu contraint la donne ; les mondes rendus comptent.
                    if let Some(world) = world {
                        assert!(respects(&world.hands), "{:?}", world.hands);
                        checked += 1;
                    }
                }
            }
            let worlds = UniformWorldSource.worlds(&view, viewer, 50, &mut rng).unwrap();
            assert!(worlds.iter().all(respects));
            // Un monde qui donne la retourne à un autre siège caché est rejeté.
            let other = (0..4u8).find(|&o| o != taker && o != viewer && s.hands[o as usize] != 0).unwrap();
            let mut wrong = s.hands;
            let swap = wrong[other as usize] & wrong[other as usize].wrapping_neg();
            wrong[taker as usize] = wrong[taker as usize] & !turned | swap;
            wrong[other as usize] = wrong[other as usize] & !swap | turned;
            assert_eq!(retain_valid(vec![s.hands, wrong], &view, viewer), vec![s.hands]);
        }
        assert!(checked > 2000, "{checked}");
    }

    /// CLA-04 (ARB-08) : 3 000 donnes classiques avec annonces, jouées jusqu'au bout. Le
    /// score porte les annonces retenues ; en chute, celles du preneur ne vont à personne
    /// (pas de transfert, écart assumé à Belote.com) ; un capot de la défense lui vaut 252.
    #[test]
    fn classic_announcements_are_not_transferred_and_defense_capot_scores_252() {
        use crate::announce::default_declaration;
        use crate::scoring::{score_deal, DealOutcome};
        use crate::ruleset::ScoringPolicy;
        let mut rng = StdRng::seed_from_u64(0xC1A_0401);
        let (mut lost, mut kept, mut defense_kept) = (0, 0, 0);
        for deal in 0..3000u32 {
            let mut s = deal_random_turn_up((deal % 4) as u8, classic(true), &mut rng);
            apply_take(&mut s, if deal % 3 == 0 { TAKE_PASS } else { TAKE }).unwrap();
            while s.phase == Phase::Taking {
                let legal = legal_takes(&s);
                let choice = (0..NUM_TAKE_ACTIONS as u8).filter(|a| legal & 1 << a != 0 && *a != TAKE_PASS).next();
                apply_take(&mut s, choice.unwrap_or(TAKE_PASS)).unwrap();
            }
            while !s.is_terminal() {
                let action = if s.awaiting_declaration() {
                    default_declaration(&s)
                } else {
                    let options: Vec<Card> = CardIter(s.legal_actions() as u32).collect();
                    options[rng.gen_range(0..options.len())]
                };
                step_v2(&mut s, action).unwrap();
            }
            if s.contract.value == 0 {
                continue;
            }
            let retained = s.retained_announcements().points.map(|p| p as i16);
            let b = s.deal_breakdown().unwrap();
            assert_eq!(b, score_deal(ScoringPolicy::Classic, &DealOutcome::from_state(&s)).unwrap());
            let taker = s.contract.team as usize;
            let defense = 1 - taker;
            if b.made {
                assert_eq!(b.announcements, retained);
                kept += usize::from(retained[taker] > 0);
            } else {
                // Chute : T = B_T, les annonces du preneur ne sont ni comptées ni transférées.
                assert_eq!((b.announcements[taker], b.credited[taker]), (0, b.belote[taker]));
                let capot = if s.tricks_won[defense] == 8 { 90 } else { 0 };
                assert_eq!(b.credited[defense], 162 + b.belote[defense] + retained[defense] + capot);
                lost += usize::from(retained[taker] > 0);
                defense_kept += usize::from(retained[defense] > 0);
            }
        }
        assert!(lost > 20 && kept > 50 && defense_kept > 10, "{lost} {kept} {defense_kept}");
    }

    /// CLA-04 : capot de la défense dans une donne classique jouée. Est-Ouest ont les huit
    /// trèfles et tous les maîtres ; Nord prend à trèfle au second tour sans en avoir. Quoi
    /// qu'on joue, la défense fait les huit plis : 162 + 90, plus ses annonces et sa belote.
    #[test]
    fn a_played_defense_capot_scores_252_plus_announcements() {
        use crate::announce::default_declaration;
        // Mains finales : Nord 7 8 9♠, 7 8♥, 7 8 9♦ (7♦ retourné) ; Sud V D♠, 9 V D♥, V D R♦ ;
        // Est R 10 A♠, A♥, 7 8 9 V♣ ; Ouest D R♥, 10 A♦, D R 10 A♣. Donneur Ouest : Nord
        // reçoit le complément le premier (deux cartes), puis Est, Sud, Ouest (trois).
        let first = [[0u8, 1, 2, 8, 9], [7, 6, 5, 15, 24], [3, 4, 10, 11, 12], [14, 13, 23, 22, 28]];
        let mut deck: Vec<Card> = first.concat();
        deck.push(16);
        deck.extend([17, 18, 25, 26, 27, 19, 20, 21, 29, 30, 31]);
        let deck: [Card; 32] = deck.try_into().unwrap();
        let mut rng = StdRng::seed_from_u64(0xC1A_0402);
        for _ in 0..20 {
            let mut s = deal_turn_up(3, &deck, classic(true));
            for _ in 0..4 {
                apply_take(&mut s, TAKE_PASS).unwrap();
            }
            apply_take(&mut s, CHOOSE_TRUMP + 3).unwrap();
            assert_eq!((s.last_bidder, s.contract.trump), (0, 3));
            assert_eq!(s.hands[3], (1 << 13) | (1 << 14) | (1 << 22) | (1 << 23) | (0xF << 28));
            while !s.is_terminal() {
                let action = if s.awaiting_declaration() {
                    default_declaration(&s)
                } else {
                    let legal: Vec<Card> = CardIter(s.legal_actions() as u32).collect();
                    legal[rng.gen_range(0..legal.len())]
                };
                step_v2(&mut s, action).unwrap();
            }
            assert_eq!(s.tricks_won, [0, 8]);
            let b = s.deal_breakdown().unwrap();
            let a = s.retained_announcements().points.map(|p| p as i16);
            assert!(!b.made);
            assert_eq!((b.capot_bonus, b.announcements[0]), ([0, 90], 0));
            assert_eq!(b.credited, [b.belote[0], 252 + b.belote[1] + a[1]]);
        }
    }

    #[test]
    fn turn_up_cards_redo_the_deal() {
        let mut rng = StdRng::seed_from_u64(0xC1A_0007);
        for _ in 0..200 {
            let d = deck(&mut rng);
            let s = deal_turn_up(2, &d, classic(false));
            let (turned, talon) = turn_up_cards(&s.hands, s.turn_up).unwrap();
            assert_eq!((turned, &talon[..]), (d[20], &d[21..]));
        }
        assert_eq!(turn_up_cards(&[0; 4], 0), None);
    }

    #[test]
    fn only_turn_up_rules_deal_a_turned_card() {
        let d: [Card; NUM_CARDS] = core::array::from_fn(|i| i as Card);
        let coinche = Ruleset::check(Profile::HouseCoinche, Options::defaults(Profile::HouseCoinche)).unwrap().id();
        assert!(std::panic::catch_unwind(|| deal_turn_up(0, &d, coinche)).is_err());
        assert_eq!(GameState::new(0, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]).turned_card(), None);
        let s = deal_turn_up(0, &d, classic(false));
        assert_eq!(s.turned_card(), Some(20));
        assert_eq!(talon(&s), ALL_CARDS & !((1 << 21) - 1));
    }
}
