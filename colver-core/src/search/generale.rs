//! Objectif de recherche de la générale (GEN-03).
//!
//! Une générale annoncée ne dépend pas des points : elle est réussie si et seulement si
//! le déclarant fait **seul** les huit plis (ARB-07, T06). Le solveur double-dummy de
//! [`crate::solver`] maximise des points par camp et ne connaît que les plis par camp
//! (clé de transposition, bornes) : il ne sait pas dire si un pli revient au partenaire.
//! D'où cette recherche à part, booléenne, à information complète :
//!
//! - le camp du déclarant (déclarant **et** partenaire) cherche un coup qui garde tous
//!   les plis au déclarant ; le partenaire coopère donc, en se défaussant plutôt qu'en
//!   prenant, dans la mesure où la légalité le lui permet ;
//! - la défense cherche un coup qui fait perdre un pli au déclarant ;
//! - un pli gagné par un autre joueur que le déclarant termine la recherche : chute.
//!
//! La légalité vient du moteur (`play::legal_plays`, sous les règles de l'état). Les
//! positions de début de pli sont mémorisées : tant que la générale tient, c'est le
//! déclarant qui entame, si bien que les quatre mains suffisent à les identifier.
//!
//! Comme le solveur, c'est un oracle de simulation : il lit les quatre mains, et ne
//! sert qu'à l'intérieur d'une recherche sur mondes échantillonnés (IS-DD).

use std::collections::HashMap;

use crate::card::{CardSet, EMPTY};
use crate::play;
use crate::state::{GameState, Phase};

/// Le déclarant d'une générale en cours de jeu, ou `None` si l'état n'en joue pas une.
pub fn declarer(state: &GameState) -> Option<u8> {
    (state.phase == Phase::Playing && state.contract.is_generale()).then_some(state.last_bidder)
}

/// Le déclarant fait-il seul tous les plis de la donne, en jeu parfait des deux camps ?
/// Faux si un pli terminé est déjà allé à un autre joueur.
///
/// # Panics
/// Si l'état ne joue pas une générale.
pub fn declarer_takes_all(state: &GameState) -> bool {
    let declarer = declarer(state).expect("l'état joue une générale");
    if !all_tricks_to(state, declarer) {
        return false;
    }
    wins_all_remaining(state, declarer, &mut HashMap::new())
}

/// [`declarer_takes_all`] après chaque coup légal du joueur actif : `(carte, réussie)`,
/// dans l'ordre croissant des cartes.
///
/// # Panics
/// Si l'état ne joue pas une générale.
pub fn generale_root_scores(state: &GameState) -> Vec<(u8, bool)> {
    let declarer = declarer(state).expect("l'état joue une générale");
    let alive = all_tricks_to(state, declarer);
    let mut memo = HashMap::new();
    cards(play::legal_plays(state))
        .map(|card| {
            let made = alive && {
                let mut next = *state;
                next.step(card);
                after_move(&next, tricks_done(state), declarer, &mut memo)
            };
            (card, made)
        })
        .collect()
}

/// Nombre de plis terminés (`trick_count` compte les cartes du pli en cours).
fn tricks_done(state: &GameState) -> u8 {
    state.tricks_won[0] + state.tricks_won[1]
}

/// Les plis terminés sont-ils tous au déclarant ?
fn all_tricks_to(state: &GameState, declarer: u8) -> bool {
    (0..tricks_done(state) as usize).all(|i| state.trick_winner_at(i) == Some(declarer))
}

fn cards(set: CardSet) -> impl Iterator<Item = u8> {
    (0..32u8).filter(move |&c| set >> c & 1 == 1)
}

/// Valeur d'une position atteinte par un coup joué depuis un état à `tricks_before`
/// plis terminés.
fn after_move(next: &GameState, tricks_before: u8, declarer: u8, memo: &mut HashMap<u128, bool>) -> bool {
    if tricks_done(next) > tricks_before && next.trick_winner_at(tricks_before as usize) != Some(declarer) {
        return false;
    }
    if next.phase != Phase::Playing {
        return true;
    }
    wins_all_remaining(next, declarer, memo)
}

/// Le déclarant gagne-t-il tous les plis restants, à partir de cette position (les plis
/// déjà terminés ne comptent pas) ?
fn wins_all_remaining(state: &GameState, declarer: u8, memo: &mut HashMap<u128, bool>) -> bool {
    let trick_start = state.current_trick.iter().all(|&c| c == EMPTY);
    let key = trick_start.then(|| {
        state.hands.iter().enumerate().fold(0u128, |k, (s, &h)| k | u128::from(h) << (32 * s))
    });
    if let Some(value) = key.and_then(|k| memo.get(&k)) {
        return *value;
    }
    let ours = state.current_player % 2 == declarer % 2;
    let mut moves = cards(play::legal_plays(state)).map(|card| {
        let mut next = *state;
        next.step(card);
        after_move(&next, tricks_done(state), declarer, memo)
    });
    // Le camp du déclarant cherche un coup gagnant, la défense un coup qui fait chuter.
    let value = if ours { moves.any(|made| made) } else { moves.all(|made| made) };
    if let Some(k) = key {
        memo.insert(k, value);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bid_schema::apply_bid;
    use crate::ruleset::RulesetId;

    const N: u8 = 0;

    /// Donneur Ouest : Nord parle en premier et annonce une générale à pique, sous la
    /// coinche de tes règles avec générale (id 12). Nord entame (ARB-07).
    fn generale_by_north(hands: [CardSet; 4]) -> GameState {
        let mut state = GameState::new(3, hands);
        state.ruleset = RulesetId::from_raw(12);
        apply_bid(&mut state, 63).unwrap();
        assert_eq!((declarer(&state), state.current_player), (Some(N), N));
        state
    }

    #[test]
    fn eight_trumps_make_the_generale_whatever_the_lead() {
        let state = generale_by_north([0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
        assert!(declarer_takes_all(&state));
        let roots = generale_root_scores(&state);
        assert_eq!(roots.len(), 8);
        assert!(roots.iter().all(|&(_, made)| made));
    }

    /// Fin de donne où seul le partenaire peut prendre un pli : Sud a les huit atouts,
    /// Nord des cartes maîtresses à cœur et à carreau. Sud, sans cœur ni carreau, doit
    /// couper le pli de son partenaire, faute d'autre carte : chute quoi que fasse Nord.
    #[test]
    fn a_partner_forced_to_take_a_trick_sinks_the_generale() {
        // Nord : A, 10, R, D à cœur et à carreau. Est et Ouest : le reste, sauf les piques.
        let north = 0xF0 << 8 | 0xF0 << 16;
        let east = 0x0F << 8 | 0x0F << 24;
        let west = 0x0F << 16 | 0xF0 << 24;
        let south = 0xFF;
        assert_eq!(north | east | west | south, u32::MAX);
        let state = generale_by_north([north, east, south, west]);
        assert!(!declarer_takes_all(&state));
        assert!(generale_root_scores(&state).iter().all(|&(_, made)| !made));
    }

    /// Le bon ordre compte : Nord a sept atouts et l'as de cœur ; Est a le 7 d'atout et
    /// pas de cœur. Atout d'abord : Est doit fournir son 7, puis l'as de cœur passe. As de
    /// cœur d'abord : Est coupe.
    #[test]
    fn the_root_scores_tell_the_safe_lead_from_the_losing_one() {
        let hands = [0xFE | 1 << 15, 1 | 0x7F << 16, 0x7F << 8 | 1 << 23, 0xFF << 24];
        assert_eq!(hands.iter().fold(0, |a, h| a | h), u32::MAX);
        let state = generale_by_north(hands);
        assert!(declarer_takes_all(&state));
        for (card, made) in generale_root_scores(&state) {
            assert_eq!(made, card < 8, "{}", crate::card::card_name(card));
        }
    }

    /// Le partenaire coopère : Nord entame l'as de trèfle ; Sud, sans trèfle, pourrait
    /// couper du 7 d'atout et prendre le pli, mais se défausse d'un carreau.
    #[test]
    fn the_partner_discards_rather_than_taking_a_trick() {
        let hands = [0xFE | 1 << 31, 0xFF << 8, 1 | 0x7F << 16, 1 << 23 | 0x7F << 24];
        assert_eq!(hands.iter().fold(0, |a, h| a | h), u32::MAX);
        let state = generale_by_north(hands);
        let roots = generale_root_scores(&state);
        assert_eq!(roots.iter().find(|&&(c, _)| c == 31), Some(&(31, true)));
        assert!(roots.iter().all(|&(_, made)| made));
    }

    #[test]
    fn a_lost_trick_is_final() {
        let hands = [0xFE | 1 << 15, 1 | 0x7F << 16, 0x7F << 8 | 1 << 23, 0xFF << 24];
        let mut state = generale_by_north(hands);
        // As de cœur, Est coupe : le pli est à Est.
        for card in [15, 0] {
            state.step(card);
        }
        while tricks_done(&state) == 0 {
            state.step(play::legal_plays(&state).trailing_zeros() as u8);
        }
        assert_eq!(state.trick_winner_at(0), Some(1));
        assert!(!declarer_takes_all(&state));
        assert!(generale_root_scores(&state).iter().all(|&(_, made)| !made));
    }

    /// Sans mémoire, la même recherche : la mémoire des débuts de pli ne change aucun
    /// résultat, sur des générales jouées au hasard jusqu'à deux à cinq plis de la fin.
    #[test]
    fn memo_matches_plain_search() {
        fn plain(state: &GameState, declarer: u8) -> bool {
            let ours = state.current_player % 2 == declarer % 2;
            let mut moves = cards(play::legal_plays(state)).map(|card| {
                let mut next = *state;
                next.step(card);
                let before = tricks_done(state);
                if tricks_done(&next) > before && next.trick_winner_at(before as usize) != Some(declarer) {
                    return false;
                }
                next.phase != Phase::Playing || plain(&next, declarer)
            });
            if ours { moves.any(|m| m) } else { moves.all(|m| m) }
        }
        let mut seed = 0x6E03u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let (mut checked, mut made) = (0, 0);
        // Atout couleur, tout-atout et sans-atout à tour de rôle (TRU-05).
        let trumps = [0, crate::state::TRUMP_ALL, crate::state::TRUMP_NONE];
        let mut made_by_mode = [0usize; 3];
        for n in 0..900 {
            let mut deck: Vec<u8> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| deck[p * 8..p * 8 + 8].iter().fold(0u32, |a, &c| a | 1 << c));
            let mut state = generale_by_north(hands);
            state.contract.trump = trumps[n % 3];
            let stop = 3 + n % 4; // 5 à 2 plis restants
            while (tricks_done(&state) as usize) < stop {
                let legal = play::legal_plays(&state);
                let k = next() % legal.count_ones() as usize;
                state.step(cards(legal).nth(k).unwrap());
            }
            if state.phase != Phase::Playing {
                continue;
            }
            let value = wins_all_remaining(&state, N, &mut HashMap::new());
            assert_eq!(value, plain(&state, N), "donne {n}, atout {}", state.contract.trump);
            checked += 1;
            made += usize::from(value);
            made_by_mode[n % 3] += usize::from(value);
        }
        assert!(checked > 700 && made < checked, "{made} / {checked}");
        assert!(made_by_mode.iter().all(|&m| m > 5), "{made_by_mode:?}");
    }
}
