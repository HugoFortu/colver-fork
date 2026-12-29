//! Enchères à tout-atout et sans-atout pour les enchérisseurs heuristiques (TRU-06).
//!
//! Les enchérisseurs de Colver (`heuristic`, `smart`, `improved*`, `maxi`, `bid_a_dd`) ne
//! connaissent que l'atout couleur, et lisent `last_bid_suit` comme une couleur. Cette
//! couche se place devant eux ([`with_all_or_no_trump`]) et répond au **schéma v2**
//! (`bid_schema`) :
//!
//! - sous un profil sans TA/SA (dont `upstream_legacy`), elle rend la main à l'enchérisseur
//!   couleur sans rien changer : même réponse, bit pour bit ;
//! - quand la plus haute enchère est TA ou SA, l'enchérisseur couleur n'est pas consulté :
//!   [`answer_all_or_no_trump`] passe, soutient le partenaire, coinche ou surenchérit ;
//! - sinon, elle compare l'enchère couleur proposée à ce que vaut la main en TA et en SA,
//!   et annonce TA ou SA quand ils valent autant ou davantage.
//!
//! Les seuils viennent de `bin/all_no_calibrate.rs` : points double-dummy du camp preneur
//! selon le score de la main, à taux de réussite égal à celui des seuils couleur. Ce sont
//! des choix de bot, pas des règles.

use crate::bid_schema::{legal_bid_mask, BidAction, BidMask, BidMode};
use crate::bidding::{BID_COINCHE, BID_PASS};
use crate::card::*;
use crate::ruleset::TrumpModes;
use crate::state::{GameState, TRUMP_ALL, TRUMP_NONE};

use super::eval_helpers::{evaluate_for_trump, score_to_bid_value};

/// Le profil de la donne permet-il TA et SA ?
pub fn allows_all_or_no_trump(state: &GameState) -> bool {
    state.ruleset.rules().is_some_and(|r| r.trumps == TrumpModes::ColourAllNo)
}

/// Score d'une main jouée à tout-atout : chaque couleur se joue comme un atout, sans coupe.
/// Ce qui compte, ce sont les cartes maîtresses (V, puis 9, A… en séquence) et la longueur
/// derrière un valet, qui fait tomber les cartes adverses.
pub fn evaluate_all_trump(hand: CardSet) -> u16 {
    let mut score = 0u16;
    for &suit in &ALL_SUITS {
        let bits = suit_bits(hand, suit);
        let len = bits.count_ones() as u16;
        let (jack, nine, ace, ten) = (bits & 1 << 3 != 0, bits & 1 << 2 != 0, bits & 1 << 7 != 0, bits & 1 << 6 != 0);
        if jack {
            score += 7;
            if len > 2 {
                score += len - 2;
            }
        }
        score += match (nine, jack) {
            (false, _) => 0,
            (true, true) => 5,
            (true, false) if len >= 3 => 3,
            (true, false) => 1,
        };
        if ace {
            score += if jack && nine { 3 } else { 1 };
        }
        if ten && jack && nine && ace {
            score += 2;
        }
    }
    score
}

/// Score d'une main jouée à sans-atout : as, puis 10, R… en séquence, et la longueur
/// derrière un as, qui devient maîtresse une fois les hautes cartes tombées.
pub fn evaluate_no_trump(hand: CardSet) -> u16 {
    let mut score = 0u16;
    for &suit in &ALL_SUITS {
        let bits = suit_bits(hand, suit);
        let len = bits.count_ones() as u16;
        let (ace, ten, king, queen) = (bits & 1 << 7 != 0, bits & 1 << 6 != 0, bits & 1 << 5 != 0, bits & 1 << 4 != 0);
        if ace {
            score += 7;
            if len > 3 {
                score += 2 * (len - 3);
            }
        }
        score += match (ten, ace) {
            (false, _) => 0,
            (true, true) => 5,
            (true, false) if len >= 3 => 2,
            (true, false) => 0,
        };
        if king {
            score += if ace && ten { 3 } else if len >= 4 { 1 } else { 0 };
        }
        if queen && ace && ten && king {
            score += 2;
        }
    }
    score
}

/// Montant (en dizaines, 8 = 80) que vaut un score TA ou SA, ou 0 pour passer.
/// Seuils calibrés au double-dummy (voir l'en-tête du module).
pub(crate) fn all_or_no_trump_value(score: u16, trump: u8) -> u8 {
    // (score minimal, montant), du plus haut au plus bas.
    // `all_no_calibrate` (3 000 donnes, graine 1) : chaque seuil donne au moins le taux de
    // « DD ≥ montant » de la tranche couleur du même montant (57 à 67 %). Pas de 130 :
    // trop peu de mains pour le mesurer.
    const ALL_TRUMP: [(u16, u8); 5] = [(33, 12), (27, 11), (23, 10), (19, 9), (14, 8)];
    const NO_TRUMP: [(u16, u8); 5] = [(29, 12), (25, 11), (20, 10), (16, 9), (12, 8)];
    let table = if trump == TRUMP_ALL { &ALL_TRUMP } else { &NO_TRUMP };
    table.iter().find(|&&(min, _)| score >= min).map_or(0, |&(_, value)| value)
}

/// Meilleur mode sans atout couleur pour cette main : `(mode, montant)`, montant 0 si aucun.
fn best_all_or_no_trump(hand: CardSet) -> (u8, u8) {
    let ta = all_or_no_trump_value(evaluate_all_trump(hand), TRUMP_ALL);
    let sa = all_or_no_trump_value(evaluate_no_trump(hand), TRUMP_NONE);
    if ta >= sa { (TRUMP_ALL, ta) } else { (TRUMP_NONE, sa) }
}

fn mode_of(trump: u8) -> BidMode {
    if trump == TRUMP_ALL { BidMode::AllTrump } else { BidMode::NoTrump }
}

/// Indice v2 d'une enchère à `value` dizaines dans `mode`, si elle est légale ici.
fn legal_points(mask: BidMask, value: u8, mode: BidMode) -> Option<u8> {
    let index = BidAction::Points { value, mode }.index()?;
    mask.contains(index).then_some(index)
}

/// Montant d'une enchère couleur v1 (passe, coinche et capot exclus).
fn colour_value(action: u8) -> Option<u8> {
    (1..=36).contains(&action).then(|| (action - 1) / 4 + 8)
}

/// L'enchère du bot, au schéma v2 : `colour` est l'enchérisseur couleur (schéma v1),
/// consulté seulement quand la plus haute enchère n'est pas TA/SA.
pub fn with_all_or_no_trump(state: &GameState, colour: impl FnOnce(&GameState) -> u8) -> u8 {
    if !allows_all_or_no_trump(state) {
        return colour(state);
    }
    if state.last_bid_value > 0 && state.last_bid_suit >= TRUMP_ALL {
        return answer_all_or_no_trump(state);
    }
    let proposed = colour(state);
    // Coinche, surcoinche, capot : l'enchérisseur couleur a une raison précise, on la suit.
    let proposed_value = match proposed {
        BID_PASS => 0,
        a => match colour_value(a) {
            Some(v) => v,
            None => return proposed,
        },
    };
    let player = state.current_player as usize;
    let (trump, value) = best_all_or_no_trump(state.hands[player]);
    // Pas de surenchère sur son partenaire pour changer de mode : on le laisse jouer.
    let partner_holds = state.last_bid_value > 0 && state.last_bidder == GameState::partner(player as u8);
    // À montant égal, TA/SA : leurs seuils réussissent au moins aussi souvent que ceux de
    // la couleur au double-dummy, et l'égalité vient souvent de leur plafond à 120.
    if value > 0 && value >= proposed_value && value > state.last_bid_value && !partner_holds {
        if let Some(index) = legal_points(legal_bid_mask(state), value, mode_of(trump)) {
            return index;
        }
    }
    proposed
}

/// Réponse quand la plus haute enchère est TA ou SA, sans consulter l'enchérisseur couleur.
///
/// - Partenaire : on le soutient de 10 avec de quoi l'aider dans son mode (valets en TA, as
///   en SA), jusqu'à 120, sinon on passe.
/// - Adversaire : coinche avec deux maîtresses du mode ou plus (valets en TA, as en SA) ; sinon
///   surenchère dans le meilleur mode de sa main (TA, SA ou couleur) s'il vaut plus ; sinon
///   passe.
pub fn answer_all_or_no_trump(state: &GameState) -> u8 {
    debug_assert!(state.last_bid_suit >= TRUMP_ALL);
    let mask = legal_bid_mask(state);
    let player = state.current_player;
    let hand = state.hands[player as usize];
    let their_mode = state.last_bid_suit;
    let current = state.last_bid_value;
    let masters = |rank: u8| ALL_SUITS.iter().filter(|&&s| suit_bits(hand, s) & 1 << rank != 0).count();
    let my_masters = if their_mode == TRUMP_ALL { masters(3) } else { masters(7) };

    if state.last_bidder == GameState::partner(player) {
        if my_masters >= 1 && current < 12 {
            if let Some(index) = legal_points(mask, current + 1, mode_of(their_mode)) {
                return index;
            }
        }
        return BID_PASS;
    }
    if GameState::player_team(state.last_bidder) == GameState::player_team(player) {
        return BID_PASS; // sa propre enchère : personne d'autre n'a parlé
    }
    if my_masters >= 2 && mask.contains(BID_COINCHE) {
        return BID_COINCHE;
    }
    // Surenchère : le meilleur mode de la main, s'il vaut plus que l'enchère en cours.
    let (trump, value) = best_all_or_no_trump(hand);
    let colour = ALL_SUITS
        .iter()
        .map(|&s| (s, score_to_bid_value(evaluate_for_trump(hand, s))))
        .max_by_key(|&(_, v)| v)
        .expect("quatre couleurs");
    if value >= colour.1 && value > current {
        if let Some(index) = legal_points(mask, value, mode_of(trump)) {
            return index;
        }
    }
    if colour.1 > current {
        if let Some(index) = legal_points(mask, colour.1, BidMode::Suit(colour.0 as u8)) {
            return index;
        }
    }
    BID_PASS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bid_eval::BidFunction;
    use crate::bid_schema::apply_bid;
    use crate::ruleset::{Options, Profile, Ruleset, RulesetId};

    /// Les stratégies rapides (`bid_a_dd` résout des donnes : testée à part, sur peu de positions).
    const FAST: [BidFunction; 6] = [
        BidFunction::Heuristic,
        BidFunction::Smart,
        BidFunction::Improved,
        BidFunction::ImprovedV2,
        BidFunction::ImprovedV3,
        BidFunction::Maxi,
    ];

    fn house(all_no: bool) -> RulesetId {
        let options = Options { all_trump_no_trump: all_no, ..Options::defaults(Profile::HouseCoinche) };
        Ruleset::check(Profile::HouseCoinche, options).unwrap().id()
    }

    /// Pique 0–7, cœur 8–15, carreau 16–23, trèfle 24–31 ; rangs 7 8 9 V D R 10 A.
    fn hand(cards: &[Card]) -> CardSet {
        cards.iter().fold(0, |a, &c| a | card_to_bit(c))
    }

    /// Nord parle le premier (donneur Ouest), avec `mine` ; les autres mains complètent le jeu.
    fn first_to_speak(mine: CardSet, ruleset: RulesetId) -> GameState {
        let mut rest = CardIter(ALL_CARDS & !mine);
        let mut others = [0; 3];
        for h in &mut others {
            for _ in 0..8 {
                *h |= card_to_bit(rest.next().unwrap());
            }
        }
        let mut state = GameState::new(3, [mine, others[0], others[1], others[2]]);
        state.ruleset = ruleset;
        assert_eq!(state.current_player, 0);
        state
    }

    fn points(value: u8, mode: BidMode) -> u8 {
        BidAction::Points { value, mode }.index().unwrap()
    }

    const FOUR_JACKS: [Card; 8] = [3, 2, 7, 11, 10, 19, 16, 27]; // V9A♠ V9♥ V7♦ V♣
    const FOUR_ACES: [Card; 8] = [7, 6, 0, 15, 14, 23, 31, 29]; // A 10 7♠, A 10♥, A♦, A R♣
    const STRONG_SPADES: [Card; 8] = [3, 2, 7, 1, 0, 13, 20, 25]; // V9A87♠, R♥, D♦, 8♣

    /// Mains typiques : quatre valets → TA, quatre as avec leurs dix → SA, longue couleur
    /// maîtresse → la couleur, comme avant.
    #[test]
    fn typical_hands_bid_the_expected_mode() {
        assert_eq!(evaluate_all_trump(hand(&FOUR_JACKS)), 42);
        assert_eq!(evaluate_no_trump(hand(&FOUR_ACES)), 38);
        for f in FAST {
            let jacks = first_to_speak(hand(&FOUR_JACKS), house(true));
            assert_eq!(f.bid(&jacks), points(12, BidMode::AllTrump), "{f:?}");
            let aces = first_to_speak(hand(&FOUR_ACES), house(true));
            assert_eq!(f.bid(&aces), points(12, BidMode::NoTrump), "{f:?}");
            let spades = first_to_speak(hand(&STRONG_SPADES), house(true));
            assert_eq!(f.bid(&spades), f.colour_bid(&spades), "{f:?}");
            assert!(f.colour_bid(&spades) != BID_PASS, "{f:?}");
        }
    }

    /// Sans TA/SA au profil (dont `upstream_legacy`), la réponse est celle de l'enchérisseur
    /// couleur, bit pour bit, sur des milliers d'enchères aléatoires.
    #[test]
    fn without_all_or_no_trump_the_colour_bidder_answers() {
        let mut seed = 0x7A06u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let mut positions = 0;
        for deal in 0..1_500 {
            let mut deck: Vec<Card> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| hand(&deck[p * 8..p * 8 + 8]));
            let mut state = GameState::new((deal % 4) as u8, hands);
            state.ruleset = if deal % 2 == 0 { RulesetId::UPSTREAM_LEGACY } else { house(false) };
            while state.phase == crate::state::Phase::Bidding {
                for f in FAST {
                    assert_eq!(f.bid(&state), f.colour_bid(&state), "{f:?}");
                }
                positions += 1;
                let legal: Vec<u8> = legal_bid_mask(&state).indices().collect();
                apply_bid(&mut state, legal[next() % legal.len()]).unwrap();
            }
        }
        assert!(positions > 5_000, "{positions}");
    }

    /// Face à une enchère TA/SA : soutien du partenaire avec une maîtresse du mode, coinche
    /// de l'adversaire avec deux, surenchère dans un meilleur mode, sinon passe.
    #[test]
    fn answers_to_an_all_trump_or_no_trump_bid() {
        // Est (adversaire de Nord) a ouvert ; Sud, partenaire de Nord, ou Nord répondent.
        let opened = |mine: &[Card], bidder: u8, value: u8, mode: BidMode| {
            let mut state = first_to_speak(hand(mine), house(true));
            // Nord passe, puis Est ouvre si c'est lui, sinon Est passe et Sud ouvre.
            apply_bid(&mut state, BID_PASS).unwrap();
            if bidder == 2 {
                apply_bid(&mut state, BID_PASS).unwrap();
            }
            apply_bid(&mut state, points(value, mode)).unwrap();
            if bidder == 1 {
                apply_bid(&mut state, BID_PASS).unwrap(); // Sud
                apply_bid(&mut state, BID_PASS).unwrap(); // Ouest
            } else {
                apply_bid(&mut state, BID_PASS).unwrap(); // Ouest
            }
            assert_eq!(state.current_player, 0);
            state
        };
        // Partenaire (Sud) à TA 100 : un valet → TA 110 ; aucun → passe.
        let support = opened(&[3, 0, 1, 8, 9, 16, 17, 24], 2, 10, BidMode::AllTrump);
        assert_eq!(answer_all_or_no_trump(&support), points(11, BidMode::AllTrump));
        let none = opened(&[0, 1, 8, 9, 16, 17, 24, 25], 2, 10, BidMode::AllTrump);
        assert_eq!(answer_all_or_no_trump(&none), BID_PASS);
        // Adversaire (Est) à TA 80 : deux valets → coinche.
        let two_jacks = opened(&[3, 11, 0, 1, 16, 17, 24, 25], 1, 8, BidMode::AllTrump);
        assert_eq!(answer_all_or_no_trump(&two_jacks), BID_COINCHE);
        // Adversaire à SA 80 : quatre valets, un seul as → TA 120.
        let jacks = opened(&FOUR_JACKS, 1, 8, BidMode::NoTrump);
        assert_eq!(answer_all_or_no_trump(&jacks), points(12, BidMode::AllTrump));
        // Adversaire à TA 80 : longue couleur maîtresse → surenchère à la couleur.
        let spades = opened(&STRONG_SPADES, 1, 8, BidMode::AllTrump);
        let answer = answer_all_or_no_trump(&spades);
        assert!(matches!(BidAction::from_index(answer), Some(BidAction::Points { mode: BidMode::Suit(0), .. })), "{answer}");
    }

    /// Sous `house_coinche` avec TA/SA, sur des milliers d'enchères aléatoires (TA/SA et
    /// coinches comprises), chaque stratégie rend une enchère légale au schéma v2, sans
    /// panique ; elles annoncent TA et SA, et répondent aux enchères TA/SA.
    #[test]
    fn every_strategy_bids_legally_around_all_trump_and_no_trump() {
        let mut seed = 0x7A07u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let (mut facing, mut announced) = (0usize, [0usize; 2]);
        for deal in 0..1_500 {
            let mut deck: Vec<Card> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| hand(&deck[p * 8..p * 8 + 8]));
            let mut state = GameState::new((deal % 4) as u8, hands);
            state.ruleset = house(true);
            while state.phase == crate::state::Phase::Bidding {
                let mask = legal_bid_mask(&state);
                facing += usize::from(state.last_bid_value > 0 && state.last_bid_suit >= TRUMP_ALL);
                for f in FAST {
                    let bid = f.bid(&state);
                    assert!(mask.contains(bid), "{f:?} : {bid} illégal");
                    if let Some(BidAction::Points { mode: BidMode::AllTrump, .. }) = BidAction::from_index(bid) {
                        announced[0] += 1;
                    }
                    if let Some(BidAction::Points { mode: BidMode::NoTrump, .. }) = BidAction::from_index(bid) {
                        announced[1] += 1;
                    }
                }
                let legal: Vec<u8> = mask.indices().collect();
                // La moitié du temps, l'enchère d'une stratégie : les positions ressemblent
                // alors à de vraies enchères.
                let pick = if next() % 2 == 0 { FAST[next() % FAST.len()].bid(&state) } else { legal[next() % legal.len()] };
                apply_bid(&mut state, pick).unwrap();
            }
        }
        assert!(facing > 1_000 && announced.iter().all(|&n| n > 100), "{facing} {announced:?}");
    }

    /// `bid_a_dd` aussi, sur quelques positions face à une enchère TA/SA.
    #[test]
    fn bid_a_dd_is_safe_facing_all_trump_or_no_trump() {
        for (k, mode) in [BidMode::AllTrump, BidMode::NoTrump].into_iter().enumerate() {
            let mut state = first_to_speak(hand(&STRONG_SPADES), house(true));
            apply_bid(&mut state, BID_PASS).unwrap();
            apply_bid(&mut state, points(8 + k as u8, mode)).unwrap();
            let bid = BidFunction::BidADd.bid(&state);
            assert!(legal_bid_mask(&state).contains(bid), "{bid}");
        }
    }
}
