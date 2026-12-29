//! Heuristique de prise de la belote classique (CLA-03).
//!
//! Le preneur recevra la retourne : elle compte dans sa main, comme atout au premier tour et
//! comme carte d'à-côté au second. Une main se juge par ses atouts (valet, 9, as, 10…), leur
//! nombre, et ses as d'à-côté ; on prend à partir d'un seuil, au premier tour la couleur de la
//! retourne, au second la meilleure autre couleur.

use crate::card::*;
use crate::classic::{legal_takes, CHOOSE_TRUMP, TAKE, TAKE_PASS};
use crate::state::GameState;

/// Valeur d'une carte d'atout par rang du moteur : 7, 8, 9, V, D, R, 10, A.
const TRUMP_VALUE: [i32; 8] = [2, 2, 14, 20, 3, 4, 10, 11];
/// Rangs du moteur de l'as et du 10.
const ACE: u8 = 7;
const TEN: u8 = 6;

/// Seuil de prise : par exemple valet, 9 et un petit atout (44), ou valet, as et un petit
/// atout (41) ; pas valet et as d'à-côté seuls (33).
pub const TAKE_THRESHOLD: i32 = 40;

/// Force de `hand` (cinq cartes), retourne comprise, si l'atout est `trump`.
pub fn take_strength(hand: CardSet, turned: Card, trump: u8) -> i32 {
    let cards = hand | card_to_bit(turned);
    let mut trumps = 0;
    let mut value = 0;
    for c in CardIter(cards) {
        let (suit, rank) = (card_suit_u8(c), card_rank(c));
        if suit == trump {
            trumps += 1;
            value += TRUMP_VALUE[rank as usize];
        } else if rank == ACE {
            value += 11;
        } else if rank == TEN && cards & card_to_bit(suit * 8 + ACE) != 0 {
            value += 5;
        }
    }
    value + 8 * (trumps - 2).max(0)
}

/// Action de prise du joueur courant : prendre ou choisir si la main atteint le seuil,
/// sinon passer. Toujours légale.
///
/// # Panics
/// Hors phase de prise.
pub fn take_action(state: &GameState) -> u8 {
    let legal = legal_takes(state);
    assert_ne!(legal, 0, "pas de prise en cours");
    let hand = state.hands[state.current_player as usize];
    let turned = state.turned_card().expect("retourne de la classique");
    if legal & 1 << TAKE != 0 {
        return if take_strength(hand, turned, card_suit_u8(turned)) >= TAKE_THRESHOLD { TAKE } else { TAKE_PASS };
    }
    (0..4u8)
        .filter(|&s| legal & 1 << (CHOOSE_TRUMP + s) != 0)
        .map(|s| (take_strength(hand, turned, s), s))
        .filter(|&(strength, _)| strength >= TAKE_THRESHOLD)
        .max()
        .map_or(TAKE_PASS, |(_, s)| CHOOSE_TRUMP + s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classic::{apply_take, deal_random_turn_up, deal_turn_up};
    use crate::ruleset::{Options, Profile, Ruleset, RulesetId};
    use crate::state::Phase;
    use rand::{rngs::StdRng, SeedableRng};

    fn classic() -> RulesetId {
        Ruleset::check(Profile::HouseClassic, Options::defaults(Profile::HouseClassic)).unwrap().id()
    }

    fn card(suit: u8, rank: u8) -> Card {
        suit * 8 + rank
    }

    #[test]
    fn strength_counts_trumps_length_and_side_aces() {
        let bits = |cs: &[Card]| cs.iter().fold(0, |a, &c| a | card_to_bit(c));
        // Valet et 9 de cœur, retourne 7 de cœur : 20 + 14 + 2 + 8 (troisième atout).
        let hand = bits(&[card(1, 3), card(1, 2), card(0, 0), card(2, 1), card(3, 4)]);
        assert_eq!(take_strength(hand, card(1, 0), 1), 44);
        // Valet de cœur et as de pique, retourne 8 de cœur : 20 + 2 + 11.
        let hand = bits(&[card(1, 3), card(0, 7), card(2, 0), card(2, 1), card(3, 4)]);
        assert_eq!(take_strength(hand, card(1, 1), 1), 33);
        // Second tour à pique : la retourne (8 de cœur) n'est plus atout.
        assert_eq!(take_strength(hand, card(1, 1), 0), 11);
        // 10 gardé par l'as.
        let hand = bits(&[card(0, 7), card(0, 6), card(2, 0), card(2, 1), card(3, 4)]);
        assert_eq!(take_strength(hand, card(1, 1), 1), 11 + 5 + 2);
    }

    /// Premier tour : prise avec valet, 9 et la retourne ; second tour : la meilleure
    /// couleur au seuil, jamais celle de la retourne.
    #[test]
    fn takes_at_the_threshold_in_both_rounds() {
        // Paquet arrangé : Nord (siège 0, donneur 3) a valet, 9 et as de pique ; retourne 7 de
        // cœur ; les autres n'ont aucun cœur.
        let north = [card(0, 3), card(0, 2), card(0, 7), card(2, 0), card(3, 0)];
        let mut deck: Vec<Card> = north.to_vec();
        deck.extend((0..32).filter(|&c| card_suit_u8(c) != 1 && !north.contains(&c)).take(15));
        deck.push(card(1, 0));
        deck.extend((0..32).filter(|c| !deck.contains(c)).collect::<Vec<_>>());
        let deck: [Card; 32] = deck.try_into().unwrap();
        let mut s = deal_turn_up(3, &deck, classic());
        assert_eq!(s.current_player, 0);
        assert_eq!(take_action(&s), TAKE_PASS, "pique n'est pas la couleur de la retourne");
        for _ in 0..4 {
            assert_eq!(take_action(&s), TAKE_PASS, "siège {} sans cœur", s.current_player);
            apply_take(&mut s, TAKE_PASS).unwrap();
        }
        assert!(s.second_taking_round());
        assert_eq!(take_action(&s), CHOOSE_TRUMP, "Nord choisit pique");
    }

    /// Sur des donnes au hasard, toujours légale, et la plupart des donnes sont prises.
    #[test]
    fn heuristic_takes_most_deals_and_always_legally() {
        let mut rng = StdRng::seed_from_u64(0xC1A_0301);
        let (mut taken, mut second, deals) = (0, 0, 4000);
        for d in 0..deals {
            let mut s = deal_random_turn_up((d % 4) as u8, classic(), &mut rng);
            while s.phase == Phase::Taking {
                let action = take_action(&s);
                assert_ne!(legal_takes(&s) & 1 << action, 0);
                second += usize::from(action >= CHOOSE_TRUMP);
                apply_take(&mut s, action).unwrap();
            }
            taken += usize::from(s.phase == Phase::Playing);
        }
        assert!(taken * 100 > deals * 60 && taken < deals, "{taken} / {deals}");
        assert!(second > 100, "{second}");
    }
}
