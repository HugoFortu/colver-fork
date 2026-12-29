//! Observation de jeu de la carte `play_v2` (ML-02) : 532 flottants dans [0, 1], communs à
//! tous les profils.
//!
//! Elle ne lit que ce que le joueur `viewer` sait à table :
//! - sa main ;
//! - les cartes jouées et par qui ;
//! - le contrat ;
//! - les déclarations telles qu'il les voit : nature seule avant la résolution pour les
//!   autres, annonce entière après si elle est retenue ;
//! - la belote ;
//! - la retourne ;
//! - les enchères passées (`bids`, l'historique `(siège, action v2)` de la boucle de jeu).
//!
//! Jamais les mains des autres, ni l'ordre du talon. Les sièges sont relatifs au joueur :
//! 0 lui-même, 1 le suivant, 2 son partenaire, 3 le précédent. Les cartes gardent leur indice
//! moteur (`couleur × 8 + rang`) : l'atout est dit par le contrat, pas par une permutation
//! des couleurs.
//!
//! | Section | Début | Taille |
//! |---|---|---|
//! | profil (5, un seul à 1) | 0 | 5 |
//! | options : annonces, TA/SA, générale | 5 | 3 |
//! | main | 8 | 32 |
//! | cartes jouées, par siège relatif | 40 | 4 × 32 |
//! | pli en cours, carte de chaque siège relatif | 168 | 4 × 32 |
//! | entameur du pli en cours | 296 | 4 |
//! | atout : ♠ ♥ ♦ ♣ TA SA | 300 | 6 |
//! | nature : points, capot, générale, prise | 306 | 4 |
//! | valeur des points / 16 | 310 | 1 |
//! | preneur | 311 | 4 |
//! | coinche : aucune, coinché, surcoinché | 315 | 3 |
//! | plis gagnés / 8 et points / 162, son camp puis l'autre | 318 | 4 |
//! | belote, rebelote, par siège relatif | 322 | 4 × 2 |
//! | déclaration par siège : en attente, rien, tierce, cinquante, cent, carré, connue | 330 | 4 × 7 |
//! | cartes révélées par une annonce, sièges 1 à 3 | 358 | 3 × 32 |
//! | annonces résolues | 454 | 1 |
//! | retourne de la classique | 455 | 32 |
//! | prise au second tour | 487 | 1 |
//! | enchères par siège : points max / 16, capot, générale, mode (6), coinche, surcoinche | 488 | 4 × 11 |

use crate::announce::{self, Declaration, Nature};
use crate::bid_schema::{BidAction, BidMode};
use crate::card::*;
use crate::ruleset::Profile;
use crate::state::*;

pub const DIM: usize = 532;

const PROFILE: usize = 0;
const OPTIONS: usize = 5;
const HAND: usize = 8;
const PLAYED: usize = 40;
const TRICK: usize = 168;
const LEADER: usize = 296;
const TRUMP: usize = 300;
const KIND: usize = 306;
const VALUE: usize = 310;
const TAKER: usize = 311;
const COINCHE: usize = 315;
const PROGRESS: usize = 318;
const BELOTE: usize = 322;
const DECLARED: usize = 330;
const REVEALED: usize = 358;
const RESOLVED: usize = 454;
const TURNED: usize = 455;
const SECOND_ROUND: usize = 487;
const BIDS: usize = 488;
const _: () = assert!(BIDS + 4 * 11 == DIM);

/// Écrit l'observation de `viewer` dans `out` (au moins [`DIM`] flottants ; les [`DIM`]
/// premiers sont écrasés).
pub fn write(out: &mut [f32], state: &GameState, viewer: u8, bids: &[(u8, u8)]) {
    let out = &mut out[..DIM];
    out.fill(0.0);
    let rel = |seat: u8| ((seat + 4 - viewer) % 4) as usize;
    let mine = (viewer % 2) as usize;

    // Ce que le joueur voit des déclarations : les mêmes masques que sa vue (agent::masked_view).
    let mut view = *state;
    announce::mask_declarations(&mut view, viewer);
    crate::classic::mask_turn_up(&mut view);

    if let Some(profile) = state.ruleset.profile() {
        out[PROFILE + Profile::ALL.iter().position(|&p| p == profile).expect("profil connu")] = 1.0;
        for bit in 0..3 {
            out[OPTIONS + bit] = f32::from(state.ruleset.as_u8() & 1 << bit != 0);
        }
    }
    set_cards(out, HAND, state.hands[viewer as usize]);

    let completed = (state.tricks_won[0] + state.tricks_won[1]) as usize;
    for trick in &state.trick_history[..completed.min(8)] {
        for seat in 0..4u8 {
            out[PLAYED + 32 * rel(seat) + trick[seat as usize] as usize] = 1.0;
        }
    }
    if state.phase == Phase::Playing {
        for i in 0..state.trick_count {
            let seat = (state.trick_lead + i) % 4;
            let card = state.current_trick[seat as usize] as usize;
            out[PLAYED + 32 * rel(seat) + card] = 1.0;
            out[TRICK + 32 * rel(seat) + card] = 1.0;
        }
        out[LEADER + rel(state.trick_lead)] = 1.0;
    }

    let c = &state.contract;
    if !matches!(state.phase, Phase::Bidding | Phase::Taking) && c.value != 0 {
        out[TRUMP + c.trump as usize] = 1.0;
        let kind = if c.is_take() {
            3
        } else if c.is_generale() {
            2
        } else if c.is_capot() {
            1
        } else {
            out[VALUE] = f32::from(c.value) / 16.0;
            0
        };
        out[KIND + kind] = 1.0;
        out[TAKER + rel(state.last_bidder)] = 1.0;
        out[COINCHE + (c.coinche as usize).min(2)] = 1.0;
        if let Some(turned) = view.turned_card() {
            out[SECOND_ROUND] = f32::from(c.is_take() && card_suit_u8(turned) != c.trump);
        }
    }

    let theirs = 1 - mine;
    out[PROGRESS] = f32::from(state.tricks_won[mine]) / 8.0;
    out[PROGRESS + 1] = f32::from(state.tricks_won[theirs]) / 8.0;
    out[PROGRESS + 2] = (f32::from(state.points[mine]) / 162.0).min(1.0);
    out[PROGRESS + 3] = (f32::from(state.points[theirs]) / 162.0).min(1.0);

    if !matches!(state.phase, Phase::Bidding | Phase::Taking) {
        for suit in 0..4 {
            let (status, seat) = state.belote_in_suit(suit);
            if status >= 1 {
                out[BELOTE + 2 * rel(seat)] = 1.0;
            }
            if status >= 2 {
                out[BELOTE + 2 * rel(seat) + 1] = 1.0;
            }
        }
    }

    if view.has_announcements() && !matches!(state.phase, Phase::Bidding | Phase::Taking) {
        for seat in 0..4u8 {
            let base = DECLARED + 7 * rel(seat);
            match view.declaration(seat) {
                Declaration::Pending => out[base] = 1.0,
                Declaration::Nothing => out[base + 1] = 1.0,
                Declaration::Nature(n) => out[base + 2 + nature_index(n)] = 1.0,
                Declaration::Known(combo) => {
                    out[base + 2 + nature_index(combo.nature())] = 1.0;
                    out[base + 6] = 1.0;
                    if seat != viewer {
                        set_cards(out, REVEALED + 32 * (rel(seat) - 1), combo.cards());
                    }
                }
            }
        }
        out[RESOLVED] = f32::from(view.announcements_resolved());
    }
    if let Some(turned) = view.turned_card() {
        out[TURNED + turned as usize] = 1.0;
    }

    for &(seat, action) in bids {
        let base = BIDS + 11 * rel(seat % 4);
        let mode = match BidAction::from_index(action) {
            Some(BidAction::Points { value, mode }) => {
                out[base] = out[base].max(f32::from(value) / 16.0);
                mode
            }
            Some(BidAction::Capot { mode }) => {
                out[base + 1] = 1.0;
                mode
            }
            Some(BidAction::Generale { mode }) => {
                out[base + 2] = 1.0;
                mode
            }
            Some(BidAction::Coinche) => {
                out[base + 9] = 1.0;
                continue;
            }
            Some(BidAction::Surcoinche) => {
                out[base + 10] = 1.0;
                continue;
            }
            Some(BidAction::Pass) | None => continue,
        };
        let m = match mode {
            BidMode::Suit(s) => s as usize,
            BidMode::AllTrump => 4,
            BidMode::NoTrump => 5,
        };
        out[base + 3..base + 9].fill(0.0);
        out[base + 3 + m] = 1.0;
    }
}

/// L'observation de `viewer`, dans un vecteur neuf.
pub fn observe(state: &GameState, viewer: u8, bids: &[(u8, u8)]) -> Vec<f32> {
    let mut out = vec![0.0; DIM];
    write(&mut out, state, viewer, bids);
    out
}

fn set_cards(out: &mut [f32], base: usize, cards: CardSet) {
    for card in CardIter(cards) {
        out[base + card as usize] = 1.0;
    }
}

fn nature_index(n: Nature) -> usize {
    match n {
        Nature::Tierce => 0,
        Nature::Cinquante => 1,
        Nature::Cent => 2,
        Nature::Carre => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::masked_view;
    use crate::announce::{declaration_mask, NO_ANNOUNCEMENT};
    use crate::bid_schema::{legal_bid_mask, step_v2};
    use crate::ruleset::{DealPolicy, RulesetId};
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    fn every_ruleset() -> Vec<RulesetId> {
        (0..64).map(RulesetId::from_raw).filter(|id| id.rules().is_some()).collect()
    }

    fn start(ruleset: RulesetId, rng: &mut StdRng) -> GameState {
        let dealer = rng.gen_range(0..4);
        if ruleset.rules().unwrap().deal == DealPolicy::TurnUp {
            crate::classic::deal_random_turn_up(dealer, ruleset, rng)
        } else {
            let mut s = GameState::deal_random(dealer, rng);
            s.ruleset = ruleset;
            s
        }
    }

    fn random_action(s: &GameState, rng: &mut StdRng) -> u8 {
        let actions: Vec<u8> = match s.phase {
            Phase::Bidding => legal_bid_mask(s).indices().collect(),
            Phase::Taking => (0..6).filter(|a| crate::classic::legal_takes(s) & 1 << a != 0).collect(),
            Phase::Playing if s.awaiting_declaration() => {
                (0..5).filter(|k| declaration_mask(s) & 1 << k != 0).map(|k| NO_ANNOUNCEMENT + k).collect()
            }
            _ => CardIter(s.legal_actions() as u32).collect(),
        };
        let bids: Vec<u8> = actions.iter().copied().filter(|&a| a != 0).collect();
        if matches!(s.phase, Phase::Bidding | Phase::Taking) {
            // En classique, on prend moins souvent, pour que le second tour arrive.
            let eager = if s.phase == Phase::Taking { 0.3 } else { 0.6 };
            return if !bids.is_empty() && rng.gen_bool(eager) { bids[rng.gen_range(0..bids.len().min(6))] } else { 0 };
        }
        // Annoncer plutôt que renoncer, pour que les annonces se voient.
        if s.awaiting_declaration() && actions.len() > 1 {
            return actions[1];
        }
        actions[rng.gen_range(0..actions.len())]
    }

    /// Positions de jeu sous toutes les règles, avec l'historique des enchères.
    fn positions(seed: u64, deals: usize) -> Vec<(GameState, Vec<(u8, u8)>)> {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut out = Vec::new();
        for ruleset in every_ruleset() {
            for _ in 0..deals {
                let mut s = start(ruleset, &mut rng);
                let mut bids = Vec::new();
                while !s.is_terminal() {
                    if s.phase == Phase::Playing && !s.awaiting_declaration() {
                        out.push((s, bids.clone()));
                    }
                    let a = random_action(&s, &mut rng);
                    if s.phase == Phase::Bidding {
                        bids.push((s.current_player, a));
                    }
                    step_v2(&mut s, a).unwrap();
                }
            }
        }
        out
    }

    #[test]
    fn values_lie_in_0_1_and_one_hots_hold_one() {
        let positions = positions(0x0B5_0001, 15);
        assert!(positions.len() > 3000);
        for (s, bids) in &positions {
            let viewer = s.current_player;
            let o = observe(s, viewer, bids);
            assert!(o.iter().all(|&v| (0.0..=1.0).contains(&v)));
            let ones = |at: usize, n: usize| o[at..at + n].iter().filter(|&&v| v == 1.0).count();
            assert_eq!(ones(PROFILE, 5), 1);
            assert_eq!(ones(TRUMP, 6), 1);
            assert_eq!(ones(KIND, 4), 1);
            assert_eq!(ones(TAKER, 4), 1);
            assert_eq!(ones(COINCHE, 3), 1);
            assert_eq!(ones(LEADER, 4), 1);
            assert_eq!(ones(HAND, 32) as u32, s.hands[viewer as usize].count_ones());
            assert_eq!(ones(TRICK, 128), s.trick_count as usize);
            let played = s.played_cards.count_ones() as usize;
            assert_eq!(ones(PLAYED, 128), played);
        }
    }

    /// AGENTS.md, information cachée : l'observation ne dépend que de ce que le joueur voit.
    /// Sa vue masquée (mains des autres redistribuées, déclarations non résolues réduites à
    /// leur nature, ordre du talon effacé) donne exactement la même observation, et des mains
    /// adverses tirées au hasard parmi les cartes qu'il ne voit pas aussi.
    #[test]
    fn hidden_information_is_never_read() {
        let mut rng = StdRng::seed_from_u64(0x0B5_0002);
        for (s, bids) in positions(0x0B5_0003, 12) {
            for viewer in 0..4u8 {
                let o = observe(&s, viewer, &bids);
                assert_eq!(observe(&masked_view(&s, viewer, None), viewer, &bids), o);
                // Mêmes nombres de cartes, autres cartes : un monde que le joueur ne distingue pas.
                let mut other = masked_view(&s, viewer, None);
                let public = crate::classic::public_card(&s).filter(|&(seat, _)| seat != viewer);
                let mut pool: Vec<Card> = (0..4)
                    .filter(|&p| p != viewer as usize)
                    .flat_map(|p| CardIter(other.hands[p]).collect::<Vec<_>>())
                    .filter(|&c| public.is_none_or(|(_, p)| p != c))
                    .collect();
                for i in (1..pool.len()).rev() {
                    pool.swap(i, rng.gen_range(0..=i));
                }
                let mut next = pool.into_iter();
                for p in (0..4).filter(|&p| p != viewer as usize) {
                    let keep = public.filter(|&(seat, _)| seat as usize == p).map_or(0, |(_, c)| card_to_bit(c));
                    let n = other.hands[p].count_ones() as usize - keep.count_ones() as usize;
                    other.hands[p] = next.by_ref().take(n).fold(keep, |h, c| h | card_to_bit(c));
                }
                assert_eq!(observe(&other, viewer, &bids), o);
            }
        }
    }

    #[test]
    fn what_a_player_sees_is_encoded() {
        let positions = positions(0x0B5_0004, 25);
        // Tout-atout et sans-atout ont leur case ; la classique a sa retourne.
        let any = |f: &dyn Fn(&GameState, &[f32]) -> bool| {
            positions.iter().any(|(s, b)| f(s, &observe(s, s.current_player, b)))
        };
        assert!(any(&|s, o| s.contract.trump == TRUMP_ALL && o[TRUMP + 4] == 1.0));
        assert!(any(&|s, o| s.contract.trump == TRUMP_NONE && o[TRUMP + 5] == 1.0));
        assert!(any(&|s, o| s.contract.is_generale() && o[KIND + 2] == 1.0));
        assert!(any(&|s, o| s.contract.is_take() && o[KIND + 3] == 1.0 && o[TURNED..TURNED + 32].contains(&1.0)));
        assert!(any(&|s, o| s.contract.is_take() && o[SECOND_ROUND] == 1.0));
        assert!(any(&|s, o| s.contract.coinche == 1 && o[COINCHE + 1] == 1.0));
        // Une annonce d'un autre : sa nature avant la résolution, ses cartes après si elle est retenue.
        assert!(any(&|s, o| !s.announcements_resolved()
            && (1..4).any(|r| o[DECLARED + 7 * r + 2..DECLARED + 7 * r + 6].contains(&1.0))
            && o[REVEALED..REVEALED + 96].iter().all(|&v| v == 0.0)));
        assert!(any(&|s, o| s.announcements_resolved() && o[REVEALED..REVEALED + 96].contains(&1.0)));
        assert!(any(&|_, o| o[BELOTE..BELOTE + 8].contains(&1.0)));
        // Sans annonces au profil, la section reste vide.
        for (s, b) in &positions {
            if !s.has_announcements() {
                let o = observe(s, s.current_player, b);
                assert!(o[DECLARED..RESOLVED + 1].iter().all(|&v| v == 0.0));
            }
        }
    }

    #[test]
    fn bids_are_read_per_relative_seat() {
        let mut s = GameState::new(3, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
        s.ruleset = RulesetId::from_raw(15);
        // Nord 90♥, Est passe, Sud 120 TA, Ouest coinche.
        let ta_120 = BidAction::Points { value: 12, mode: BidMode::AllTrump }.index().unwrap();
        let bids = [(0, BidAction::Points { value: 9, mode: BidMode::Suit(1) }.index().unwrap()), (1, 0), (2, ta_120), (3, 41)];
        let o = observe(&s, 2, &bids);
        // Sud observe : lui-même en 0, Ouest en 1, Nord (partenaire) en 2.
        assert_eq!(o[BIDS], 0.75);
        assert_eq!(o[BIDS + 3 + 4], 1.0);
        assert_eq!(o[BIDS + 11 + 9], 1.0, "coinche d'Ouest");
        assert_eq!(o[BIDS + 22] * 16.0, 9.0);
        assert_eq!(o[BIDS + 22 + 3 + 1], 1.0, "cœur de Nord");
        assert!(o[BIDS + 33..BIDS + 44].iter().all(|&v| v == 0.0), "Est a passé");
    }
}
