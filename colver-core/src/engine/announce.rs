//! Annonces : détection des combinaisons d'une main (ANN-01, `house-rules.md` §5).
//!
//! Deux sortes de combinaisons, détectées sur la main complète, chevauchements autorisés
//! (une carte peut servir à un carré et à une suite) :
//! - **suite** : au moins trois cartes consécutives d'une même couleur dans l'**ordre
//!   naturel** 7, 8, 9, 10, V, D, R, A (pas l'ordre de force) ; tierce 20, cinquante 50,
//!   cent (5 à 8 cartes) 100 ;
//! - **carré** : les quatre cartes d'un rang, sauf 7 et 8 (interdits). Barème ARB-02 :
//!   à l'atout couleur et en TA, V 200, 9 150, A/10/R/D 100 ; en SA, A 200, 10 150,
//!   R/D/V/9 100.
//!
//! Une suite se lit sur **toute sa longueur** : sept cartes consécutives font une seule
//! suite de 7, pas une tierce et une cinquante. Une sous-suite ne bat jamais la suite qui la
//! contient (valeur, puis hauteur), et chaque joueur n'annonce que sa meilleure combinaison
//! (ARB-03) : la lire en entier ne change aucun résultat.
//!
//! La belote n'est pas une annonce (§6).
//!
//! **Comparaison** (ANN-02, §5) : la valeur d'abord ; à valeur égale (100), un carré bat une
//! suite ; entre carrés, le rang le plus haut dans l'ordre hors atout A > 10 > R > D > V > 9
//! (ARB-14) ; entre suites, la plus haute carte dans l'ordre naturel, puis, à l'atout
//! couleur, la suite d'atout. La longueur (5 à 8) ne départage pas ; en TA et SA, aucune
//! couleur n'a la priorité.
//!
//! **Attribution** (§5) : le camp qui a la meilleure annonce strictement valide toutes les
//! siennes, l'autre aucune. À égalité des meilleures, seules les annonces de cette force
//! maximale sont retenues, dans les deux camps ; les plus faibles sont perdues.
//!
//! **Déclaration** (ANN-03, ARB-03, ARB-15) : au premier pli, chaque joueur déclare une
//! annonce ou « pas d'annonce » avant de jouer sa carte, qu'il ait ou non une combinaison :
//! renoncer et n'avoir rien se disent de la même façon. Seule la [`Nature`] d'une annonce
//! est publique. À la fin du premier pli, la comparaison retient des annonces ; elles sont
//! montrées en entier, les autres ne gardent que leur nature, dans l'état même.
//!
//! Dans l'état, un octet par siège ([`GameState::declarations`]) : la déclaration et, après
//! la résolution, son sort. La déclaration est une action de jeu : [`NO_ANNOUNCEMENT`]
//! (32), ou [`ANNOUNCE`] + `k` (33 à 36) pour la `k`-ième combinaison de
//! [`combinations`] de la main. `bid_schema::step_v2` l'exige avant la première carte ;
//! les fonctions de jeu bas niveau (`apply_play`, `GameState::step`) l'ignorent, et une
//! déclaration jamais faite vaut « pas d'annonce » à la résolution.

use crate::card::*;
use crate::ruleset::AnnouncementPolicy;
use crate::state::{GameState, Phase, TRUMP_NONE};
use std::cmp::Ordering;
use std::fmt;

/// Position d'un rang moteur (0 = 7 … 7 = A, ordre de force hors atout sauf le 10) dans
/// l'ordre naturel des suites : 7 8 9 10 V D R A.
const NATURAL: [u8; 8] = [0, 1, 2, 4, 5, 6, 3, 7];
/// Rang moteur à chaque position de l'ordre naturel (inverse de `NATURAL`).
const ENGINE_RANK: [u8; 8] = [0, 1, 2, 6, 3, 4, 5, 7];

/// Une combinaison annonçable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combination {
    /// Suite de `len` cartes (3 à 8) de `suit`, dont la plus haute, dans l'ordre naturel,
    /// est de rang moteur `top`.
    Run { suit: Suit, len: u8, top: u8 },
    /// Carré du rang moteur `rank` (jamais 7 ni 8).
    Square { rank: u8 },
}

impl Combination {
    /// Valeur en points, selon l'atout du contrat (`Contract::trump` : 0–3, `TRUMP_ALL`,
    /// `TRUMP_NONE`) : seul le barème des carrés en dépend (ARB-02).
    pub fn points(self, trump: u8) -> u16 {
        match self {
            Combination::Run { len, .. } => match len {
                3 => 20,
                4 => 50,
                _ => 100,
            },
            Combination::Square { rank } => {
                let (best, second) = if trump == TRUMP_NONE { (7, 6) } else { (3, 2) };
                if rank == best {
                    200
                } else if rank == second {
                    150
                } else {
                    100
                }
            }
        }
    }

    /// Les cartes de la combinaison.
    pub fn cards(self) -> CardSet {
        match self {
            Combination::Run { suit, len, top } => {
                let high = NATURAL[top as usize];
                (high + 1 - len..=high).fold(0, |set, pos| set | card_to_bit(make_card(suit, ENGINE_RANK[pos as usize])))
            }
            Combination::Square { rank } => ALL_SUITS.iter().fold(0, |set, &s| set | card_to_bit(make_card(s, rank))),
        }
    }
}

impl Combination {
    /// Clé de force, comparable entre deux combinaisons sous le même atout : valeur, carré
    /// avant suite, hauteur (rang hors atout pour un carré, ordre naturel pour une suite),
    /// suite d'atout à l'atout couleur.
    fn strength(self, trump: u8) -> (u16, u8, u8, u8) {
        let points = self.points(trump);
        match self {
            // Le rang moteur est déjà l'ordre hors atout : 9 < V < D < R < 10 < A.
            Combination::Square { rank } => (points, 1, rank, 0),
            Combination::Run { suit, top, .. } => (points, 0, NATURAL[top as usize], u8::from(suit as u8 == trump)),
        }
    }

    /// Compare deux combinaisons sous l'atout `trump` (0–3, `TRUMP_ALL`, `TRUMP_NONE`).
    /// `Equal` ne se produit qu'entre deux suites de même valeur et même hauteur, aucune
    /// d'atout.
    pub fn compare(self, other: Combination, trump: u8) -> Ordering {
        self.strength(trump).cmp(&other.strength(trump))
    }
}

/// Meilleure combinaison d'une main sous l'atout `trump`, celle qu'un joueur annonce
/// (ARB-03 : entre combinaisons de même force, n'importe laquelle, le résultat est le même).
pub fn best(hand: CardSet, trump: u8) -> Option<Combination> {
    combinations(hand).iter().max_by(|a, b| a.compare(*b, trump))
}

/// Ce que la comparaison des annonces déclarées retient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attribution {
    /// Annonce retenue, par siège.
    pub retained: [bool; 4],
    /// Points d'annonces retenus, par camp (`siège % 2`) : le A du barème.
    pub points: [u16; 2],
}

/// Attribution des annonces déclarées (une au plus par siège, ARB-03) sous l'atout `trump`.
pub fn attribute(declared: [Option<Combination>; 4], trump: u8) -> Attribution {
    let mut out = Attribution::default();
    let best_of = |team: usize| {
        (0..4).filter(|s| s % 2 == team).filter_map(|s| declared[s]).max_by(|a, b| a.compare(*b, trump))
    };
    let keep = |seat: usize, c: Combination| match (best_of(0), best_of(1)) {
        (Some(a), Some(b)) => match a.compare(b, trump) {
            Ordering::Greater => seat % 2 == 0,
            Ordering::Less => seat % 2 == 1,
            // Égalité : seules les annonces de la force maximale.
            Ordering::Equal => c.compare(a, trump) == Ordering::Equal,
        },
        (Some(_), None) => seat % 2 == 0,
        (None, Some(_)) => seat % 2 == 1,
        (None, None) => false,
    };
    for (seat, c) in declared.iter().enumerate() {
        if let Some(c) = *c {
            if keep(seat, c) {
                out.retained[seat] = true;
                out.points[seat % 2] += c.points(trump);
            }
        }
    }
    out
}

/// Nature d'une annonce : seule information publique avant la résolution (ARB-15).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nature {
    Tierce,
    Cinquante,
    /// Suite de 5 à 8 cartes.
    Cent,
    Carre,
}

impl Nature {
    pub const ALL: [Nature; 4] = [Nature::Tierce, Nature::Cinquante, Nature::Cent, Nature::Carre];
}

impl Combination {
    pub fn nature(self) -> Nature {
        match self {
            Combination::Run { len: 3, .. } => Nature::Tierce,
            Combination::Run { len: 4, .. } => Nature::Cinquante,
            Combination::Run { .. } => Nature::Cent,
            Combination::Square { .. } => Nature::Carre,
        }
    }
}

/// Action « pas d'annonce », au premier pli, avant sa première carte.
pub const NO_ANNOUNCEMENT: u8 = 32;
/// Action « annoncer » : `ANNOUNCE + k` annonce la `k`-ième combinaison de
/// [`combinations`] de la main (`k` de 0 à 3).
pub const ANNOUNCE: u8 = 33;
/// Nombre d'actions de déclaration, de [`NO_ANNOUNCEMENT`] à `ANNOUNCE + 3`.
pub const NUM_DECLARATION_ACTIONS: usize = 5;

/// Déclaration d'un siège, telle que l'état la connaît.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declaration {
    /// Pas encore décidé : premier pli, avant sa carte.
    Pending,
    /// Pas d'annonce : rien à annoncer, ou renonciation (indiscernables, ARB-15).
    Nothing,
    /// Annonce connue en entier : avant la résolution, celle du siège lui-même (une vue
    /// masquée ne garde que la sienne) ; après, une annonce retenue.
    Known(Combination),
    /// Seule la nature est connue : avant la résolution, l'annonce d'un autre siège dans une
    /// vue masquée ; après, une annonce non retenue.
    Nature(Nature),
}

// Codage d'un octet : 0 en attente, 1 pas d'annonce, 2–7 carré (rang moteur), 8–199 suite,
// 0xF0 + nature. L'état neuf (tout à 0) n'a rien déclaré.
const PENDING: u8 = 0;
const NOTHING: u8 = 1;
const RUN_BASE: u8 = 8;
const NATURE_BASE: u8 = 0xF0;

fn encode(c: Combination) -> u8 {
    match c {
        Combination::Square { rank } => rank,
        Combination::Run { suit, len, top } => RUN_BASE + suit as u8 * 48 + (len - 3) * 8 + NATURAL[top as usize],
    }
}

fn decode(code: u8) -> Declaration {
    match code {
        PENDING => Declaration::Pending,
        2..=7 => Declaration::Known(Combination::Square { rank: code }),
        RUN_BASE..=199 => {
            let x = code - RUN_BASE;
            Declaration::Known(Combination::Run {
                suit: Suit::from_u8(x / 48),
                len: x % 48 / 8 + 3,
                top: ENGINE_RANK[(x % 8) as usize],
            })
        }
        NATURE_BASE..=0xF3 => Declaration::Nature(Nature::ALL[(code - NATURE_BASE) as usize]),
        _ => Declaration::Nothing,
    }
}

/// Déclaration refusée : pas de déclaration attendue, ou action qui n'en est pas une légale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IllegalDeclaration {
    pub index: u8,
}

impl fmt::Display for IllegalDeclaration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "déclaration {} illégale dans cette position", self.index)
    }
}

impl std::error::Error for IllegalDeclaration {}

impl GameState {
    /// Déclaration du siège `seat`.
    pub fn declaration(&self, seat: u8) -> Declaration {
        decode(self.declarations[seat as usize])
    }

    /// Le profil a des annonces (suites et carrés).
    pub fn has_announcements(&self) -> bool {
        self.ruleset.rules().is_some_and(|r| r.announcements == AnnouncementPolicy::Melds)
    }

    /// Le joueur actif doit déclarer (ou dire « pas d'annonce ») avant sa première carte.
    pub fn awaiting_declaration(&self) -> bool {
        self.phase == Phase::Playing
            && self.tricks_won[0] + self.tricks_won[1] == 0
            && self.declarations[self.current_player as usize] == PENDING
            && self.has_announcements()
    }

    /// Les annonces sont résolues : le premier pli est terminé, sous un profil à annonces.
    pub fn announcements_resolved(&self) -> bool {
        self.phase != Phase::Bidding && self.tricks_won[0] + self.tricks_won[1] > 0 && self.has_announcements()
    }

    /// Annonces retenues, une fois résolues (sinon aucune) : le A du barème par camp.
    pub fn retained_announcements(&self) -> Attribution {
        let mut out = Attribution::default();
        if !self.announcements_resolved() {
            return out;
        }
        for seat in 0..4 {
            if let Declaration::Known(c) = self.declaration(seat as u8) {
                out.retained[seat] = true;
                out.points[seat % 2] += c.points(self.contract.trump);
            }
        }
        out
    }
}

/// Ce qu'une main peut déclarer sous l'atout `trump` : bit `k` pour l'action
/// `NO_ANNOUNCEMENT + k`. « Pas d'annonce » toujours, et chaque combinaison de même force que
/// sa meilleure (ARB-03 : on n'annonce pas moins que sa meilleure).
pub fn declarable(hand: CardSet, trump: u8) -> u8 {
    let mut mask = 1;
    if let Some(top) = best(hand, trump) {
        for (k, c) in combinations(hand).iter().enumerate() {
            if c.compare(top, trump) == Ordering::Equal {
                mask |= 2 << k;
            }
        }
    }
    mask
}

/// Déclarations légales du joueur actif ([`declarable`] de sa main), 0 si aucune
/// déclaration n'est attendue.
pub fn declaration_mask(state: &GameState) -> u8 {
    if !state.awaiting_declaration() {
        return 0;
    }
    declarable(state.hands[state.current_player as usize], state.contract.trump)
}

/// Applique la déclaration du joueur actif. Refusée, sans rien changer, si elle n'est pas
/// dans [`declaration_mask`].
pub fn apply_declaration(state: &mut GameState, action: u8) -> Result<(), IllegalDeclaration> {
    let k = action.wrapping_sub(NO_ANNOUNCEMENT);
    if (k as usize) >= NUM_DECLARATION_ACTIONS || declaration_mask(state) & 1 << k == 0 {
        return Err(IllegalDeclaration { index: action });
    }
    let seat = state.current_player as usize;
    state.declarations[seat] = match k {
        0 => NOTHING,
        _ => encode(combinations(state.hands[seat]).iter().nth(k as usize - 1).expect("combinaison du masque")),
    };
    Ok(())
}

/// Déclaration que font les joueurs du moteur tant qu'ils n'en décident pas eux-mêmes
/// (ANN-05) : leur meilleure annonce, la première des ex æquo, ou « pas d'annonce ».
pub fn default_declaration(state: &GameState) -> u8 {
    let combos = declaration_mask(state) >> 1;
    if combos == 0 {
        NO_ANNOUNCEMENT
    } else {
        ANNOUNCE + combos.trailing_zeros() as u8
    }
}

/// Résolution, à la fin du premier pli : une déclaration jamais faite devient « pas
/// d'annonce », une annonce non retenue ne garde que sa nature. Les annonces dont l'état ne
/// connaît que la nature (vue masquée) n'entrent pas dans la comparaison : une recherche
/// qui simule le premier pli doit d'abord leur donner une combinaison (ANN-05).
pub(crate) fn resolve(state: &mut GameState) {
    let trump = state.contract.trump;
    let declared = core::array::from_fn(|s| match state.declaration(s as u8) {
        Declaration::Known(c) => Some(c),
        _ => None,
    });
    let attribution = attribute(declared, trump);
    for (seat, c) in declared.iter().enumerate() {
        match *c {
            Some(c) if !attribution.retained[seat] => state.declarations[seat] = NATURE_BASE + c.nature() as u8,
            None if state.declarations[seat] == PENDING => state.declarations[seat] = NOTHING,
            _ => {}
        }
    }
}

/// Ce que `viewer` a le droit de savoir des déclarations : avant la résolution, la nature
/// seule des annonces des autres sièges. Après, l'état ne contient plus que de l'information
/// publique (annonces retenues, natures).
pub fn mask_declarations(state: &mut GameState, viewer: u8) {
    if state.tricks_won[0] + state.tricks_won[1] > 0 {
        return;
    }
    for seat in (0..4).filter(|&s| s != viewer) {
        if let Declaration::Known(c) = state.declaration(seat) {
            state.declarations[seat as usize] = NATURE_BASE + c.nature() as u8;
        }
    }
}

/// Ce que les annonces révélées apprennent à tous (ANN-05) : après la résolution, les cartes
/// encore en main d'une annonce retenue sont chez son auteur (`held`), et chez personne
/// d'autre (`banned`). S'ajoute aux faits de la belote (`play::belote_facts`), que suivent
/// déterminisations, filtre des mondes et croyances.
pub fn revealed_facts(state: &GameState, held: &mut [CardSet; 4], banned: &mut [CardSet; 4]) {
    if !state.announcements_resolved() {
        return;
    }
    for seat in 0..4 {
        if let Declaration::Known(c) = state.declaration(seat as u8) {
            let rest = c.cards() & !state.played_cards;
            held[seat] |= rest;
            for other in (0..4).filter(|&o| o != seat) {
                banned[other] |= rest;
            }
        }
    }
}

/// Annonces que la donne retiendra, par camp, vues depuis l'état d'un monde : la recherche
/// les ajoute au score de chaque monde (ANN-05).
///
/// Après la résolution, ce sont les annonces retenues, publiques. Pendant le premier pli,
/// c'est l'attribution des déclarations de ce monde. Celles déjà faites comptent ; d'une
/// nature seule (vue masquée), on prend la meilleure combinaison de cette nature dans la
/// main du monde, à défaut la plus faible possible. Qui n'a pas encore déclaré annonce sa
/// meilleure combinaison, comme les joueurs du moteur. Nulles hors profil à annonces.
pub fn world_announcements(state: &GameState) -> [i16; 2] {
    if !state.has_announcements() || state.phase == Phase::Bidding {
        return [0, 0];
    }
    if state.tricks_won[0] + state.tricks_won[1] > 0 {
        return state.retained_announcements().points.map(|p| p as i16);
    }
    let trump = state.contract.trump;
    let declared = core::array::from_fn(|s| {
        // Main de départ : rien n'est encore joué hors du pli en cours.
        let played = state.current_trick[s];
        let hand = state.hands[s] | if played == EMPTY { 0 } else { card_to_bit(played) };
        match state.declaration(s as u8) {
            Declaration::Pending => best(hand, trump),
            Declaration::Nothing => None,
            Declaration::Known(c) => Some(c),
            Declaration::Nature(n) => Some(
                combinations(hand)
                    .iter()
                    .filter(|c| c.nature() == n)
                    .max_by(|a, b| a.compare(*b, trump))
                    .unwrap_or_else(|| weakest(n, trump)),
            ),
        }
    });
    attribute(declared, trump).points.map(|p| p as i16)
}

/// La plus faible combinaison d'une nature sous l'atout `trump` : suite la plus basse
/// d'une couleur qui n'est pas l'atout, carré à 100 du rang le plus bas (ARB-14).
fn weakest(n: Nature, trump: u8) -> Combination {
    let suit = Suit::from_u8(if trump < 4 { (trump + 1) % 4 } else { 0 });
    let run = |len: u8| Combination::Run { suit, len, top: ENGINE_RANK[len as usize - 1] };
    match n {
        Nature::Tierce => run(3),
        Nature::Cinquante => run(4),
        Nature::Cent => run(5),
        Nature::Carre => Combination::Square { rank: if trump == TRUMP_NONE { 2 } else { 4 } },
    }
}

/// Combinaisons d'une main : au plus deux suites (8 cartes) et deux carrés.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Combinations {
    items: [Option<Combination>; 4],
    len: u8,
}

impl Combinations {
    fn push(&mut self, c: Combination) {
        self.items[self.len as usize] = Some(c);
        self.len += 1;
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = Combination> + '_ {
        self.items[..self.len as usize].iter().map(|c| c.expect("rempli jusqu'à len"))
    }
}

/// Toutes les combinaisons de `hand` : suites maximales de chaque couleur (dans l'ordre
/// ♠ ♥ ♦ ♣, la plus basse d'abord), puis carrés (du rang moteur le plus bas au plus haut).
pub fn combinations(hand: CardSet) -> Combinations {
    let mut out = Combinations::default();
    for &suit in &ALL_SUITS {
        // Bits de la couleur réordonnés dans l'ordre naturel.
        let bits = suit_bits(hand, suit);
        let natural = (0..8).filter(|&r| bits & 1 << r != 0).fold(0u8, |m, r| m | 1 << NATURAL[r as usize]);
        let mut pos = 0u8;
        while pos < 8 {
            if natural & 1 << pos == 0 {
                pos += 1;
                continue;
            }
            let start = pos;
            while pos < 8 && natural & 1 << pos != 0 {
                pos += 1;
            }
            let len = pos - start;
            if len >= 3 {
                out.push(Combination::Run { suit, len, top: ENGINE_RANK[(pos - 1) as usize] });
            }
        }
    }
    for rank in 2..8u8 {
        if ALL_SUITS.iter().all(|&s| hand & card_to_bit(make_card(s, rank)) != 0) {
            out.push(Combination::Square { rank });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::TRUMP_ALL;

    /// Pique 0–7, cœur 8–15, carreau 16–23, trèfle 24–31 ; rangs moteur 7 8 9 V D R 10 A.
    fn hand(cards: &[Card]) -> CardSet {
        cards.iter().fold(0, |a, &c| a | card_to_bit(c))
    }

    fn found(cards: &[Card]) -> Vec<Combination> {
        combinations(hand(cards)).iter().collect()
    }

    const JACK: u8 = 3;
    const ACE: u8 = 7;
    const TEN: u8 = 6;

    /// Cas du règlement (§5) : tierce, cinquante, cent ; l'ordre naturel place le 10 entre
    /// le 9 et le valet ; carrés et leur barème selon le mode (ARB-02) ; carrés de 7 et 8
    /// interdits.
    #[test]
    fn rulebook_combinations() {
        // 9♠ 10♠ V♠ : tierce au valet (ordre naturel), pas 9-V-D.
        assert_eq!(found(&[2, 6, 3, 8, 17, 25, 28, 20]), vec![Combination::Run { suit: Suit::Spades, len: 3, top: JACK }]);
        // 9♠ V♠ D♠ sans le 10 : rien.
        assert!(found(&[2, 3, 4, 8, 17, 25, 28, 20]).is_empty());
        // R♥ A♥ D♥ V♥ : cinquante à l'as.
        assert_eq!(found(&[13, 15, 12, 11, 0, 17, 26, 20]), vec![Combination::Run { suit: Suit::Hearts, len: 4, top: ACE }]);
        // Sept carreaux consécutifs, 7 à R : une seule suite de 7, qui vaut cent.
        let seven = found(&[16, 17, 18, 22, 19, 20, 21, 0]);
        assert_eq!(seven, vec![Combination::Run { suit: Suit::Diamonds, len: 7, top: 5 }]);
        assert_eq!(seven[0].points(0), 100);
        for (len, pts) in [(3u8, 20u16), (4, 50), (5, 100), (8, 100)] {
            assert_eq!(Combination::Run { suit: Suit::Clubs, len, top: ACE }.points(TRUMP_NONE), pts);
        }
        // Carrés : V et 9 à l'atout couleur et en TA ; A et 10 en SA.
        for (rank, colour, sa) in [(JACK, 200, 100), (2, 150, 100), (ACE, 100, 200), (TEN, 100, 150), (4, 100, 100), (5, 100, 100)] {
            let sq = Combination::Square { rank };
            assert_eq!([sq.points(0), sq.points(3), sq.points(TRUMP_ALL), sq.points(TRUMP_NONE)], [colour, colour, colour, sa], "rang {rank}");
        }
        // Carrés de 7 et de 8 : interdits, donc jamais détectés.
        assert!(found(&[0, 8, 16, 24, 1, 9, 17, 25]).is_empty());
    }

    /// Un carré et une suite peuvent partager une carte : les deux sont détectés.
    #[test]
    fn a_square_and_a_run_may_share_a_card() {
        // Carré de valets, et 10♠ V♠ D♠ autour du V♠.
        let both = found(&[3, 11, 19, 27, 6, 4, 9, 17]);
        assert_eq!(both, vec![Combination::Run { suit: Suit::Spades, len: 3, top: 4 }, Combination::Square { rank: JACK }]);
        let [run, square] = [both[0], both[1]];
        assert_ne!(run.cards() & square.cards(), 0);
        assert_eq!(run.cards(), hand(&[6, 3, 4]));
        assert_eq!(square.cards(), hand(&[3, 11, 19, 27]));
        // Deux carrés et rien d'autre.
        assert_eq!(found(&[3, 11, 19, 27, 4, 12, 20, 28]), vec![Combination::Square { rank: JACK }, Combination::Square { rank: 4 }]);
    }

    /// Référence naïve : pour chaque couleur, chaque début et chaque longueur de 3 à 8 dans
    /// l'ordre naturel, la suite est retenue si toutes ses cartes sont en main et qu'elle ne
    /// se prolonge ni d'un côté ni de l'autre ; carré si les quatre cartes d'un rang de 9 à A
    /// sont en main.
    fn reference(hand: CardSet) -> Vec<Combination> {
        let has = |suit: Suit, pos: i8| (0..8).contains(&pos) && hand & card_to_bit(make_card(suit, ENGINE_RANK[pos as usize])) != 0;
        let mut out = Vec::new();
        for &suit in &ALL_SUITS {
            for start in 0..8i8 {
                for len in 3..=8i8 {
                    let end = start + len - 1;
                    if end < 8 && (start..=end).all(|p| has(suit, p)) && !has(suit, start - 1) && !has(suit, end + 1) {
                        out.push(Combination::Run { suit, len: len as u8, top: ENGINE_RANK[end as usize] });
                    }
                }
            }
        }
        for rank in 0..8u8 {
            if rank >= 2 && ALL_SUITS.iter().all(|&s| hand & card_to_bit(make_card(s, rank)) != 0) {
                out.push(Combination::Square { rank });
            }
        }
        out
    }

    /// Exhaustif sur un échantillon : 200 000 mains de 8 cartes, dont la moitié tirée dans deux
    /// couleurs seulement (suites longues et fréquentes). Mêmes combinaisons que la référence,
    /// toutes contenues dans la main, au plus quatre.
    #[test]
    fn detection_matches_a_naive_reference() {
        let mut seed = 0xA001u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let mut kinds = [0usize; 2];
        for k in 0..200_000 {
            let mut deck: Vec<Card> = if k % 2 == 0 {
                (0..32).collect()
            } else {
                let a = (next() % 4) as u8;
                let b = (a + 1 + (next() % 3) as u8) % 4;
                (0..8).flat_map(|r| [a * 8 + r, b * 8 + r]).collect()
            };
            for i in (1..deck.len()).rev() {
                deck.swap(i, next() as usize % (i + 1));
            }
            let h = hand(&deck[..8]);
            let got: Vec<Combination> = combinations(h).iter().collect();
            assert_eq!(got, reference(h), "main {h:#010x}");
            assert!(got.len() <= 4);
            for c in &got {
                assert_eq!(c.cards() & h, c.cards(), "{c:?} hors de la main {h:#010x}");
                kinds[usize::from(matches!(c, Combination::Square { .. }))] += 1;
            }
        }
        assert!(kinds[0] > 20_000 && kinds[1] > 100, "{kinds:?}");
    }

    fn run(suit: Suit, len: u8, top: u8) -> Option<Combination> {
        Some(Combination::Run { suit, len, top })
    }

    fn square(rank: u8) -> Option<Combination> {
        Some(Combination::Square { rank })
    }

    const KING: u8 = 5;
    const QUEEN: u8 = 4;

    /// Tests complémentaires du §8.
    #[test]
    fn rulebook_attributions() {
        // Tierces de même force dans chaque camp, sans annonce supérieure : 20/20 en SA, en
        // TA et à un atout que ni l'une ni l'autre n'est ; à l'atout de l'une, elle seule.
        let tierces = [run(Suit::Spades, 3, KING), run(Suit::Hearts, 3, KING), None, None];
        for trump in [TRUMP_NONE, TRUMP_ALL, 2, 3] {
            assert_eq!(attribute(tierces, trump).points, [20, 20], "atout {trump}");
        }
        assert_eq!(attribute(tierces, 0), Attribution { retained: [true, false, false, false], points: [20, 0] });
        // Deux cents égaux, tierce inférieure chez un partenaire : 100/100, tierce perdue.
        let cents = [run(Suit::Spades, 5, ACE), run(Suit::Hearts, 5, ACE), run(Suit::Diamonds, 3, QUEEN), None];
        assert_eq!(attribute(cents, TRUMP_NONE), Attribution { retained: [true, true, false, false], points: [100, 100] });
        // Suites longue et courte à hauteur égale : la longueur ne départage pas.
        let long_short = [run(Suit::Spades, 6, ACE), run(Suit::Hearts, 5, ACE), None, None];
        assert_eq!(attribute(long_short, TRUMP_NONE).points, [100, 100]);
        assert_eq!(attribute(long_short, 3).points, [100, 100]);
    }

    /// Un camp strictement meilleur valide toutes ses annonces, même plus faibles que celle
    /// de l'adversaire ; l'autre camp ne marque rien.
    #[test]
    fn the_strictly_best_team_keeps_all_its_announcements() {
        // Nord carré de valets (200), Sud tierce (20), Est cinquante (50).
        let declared = [square(JACK), run(Suit::Hearts, 4, ACE), run(Suit::Spades, 3, 2), None];
        let a = attribute(declared, 0);
        assert_eq!(a, Attribution { retained: [true, false, true, false], points: [220, 0] });
        // Sans annonce en face, tout est retenu ; sans annonce du tout, rien.
        assert_eq!(attribute([None, run(Suit::Clubs, 3, KING), None, run(Suit::Spades, 4, ACE)], 0).points, [0, 70]);
        assert_eq!(attribute([None; 4], 0), Attribution::default());
    }

    /// Hiérarchie : valeur, carré > suite à 100, rang des carrés (ARB-14), hauteur naturelle
    /// des suites, suite d'atout.
    #[test]
    fn hierarchy_of_combinations() {
        let c = |x: Option<Combination>| x.unwrap();
        // Valeur d'abord : cinquante > tierce même plus haute.
        assert_eq!(c(run(Suit::Spades, 4, 2)).compare(c(run(Suit::Hearts, 3, ACE)), 0), Ordering::Greater);
        // Carré à 100 > cent, à l'atout couleur comme en SA.
        for trump in [0, TRUMP_ALL, TRUMP_NONE] {
            assert_eq!(c(square(QUEEN)).compare(c(run(Suit::Spades, 8, ACE)), trump), Ordering::Greater, "atout {trump}");
        }
        // ARB-14 : couleur et TA, A > 10 > R > D ; SA, R > D > V > 9.
        for trump in [1, TRUMP_ALL] {
            assert_eq!(c(square(ACE)).compare(c(square(TEN)), trump), Ordering::Greater);
            assert_eq!(c(square(TEN)).compare(c(square(KING)), trump), Ordering::Greater);
            assert_eq!(c(square(KING)).compare(c(square(QUEEN)), trump), Ordering::Greater);
        }
        assert_eq!(c(square(KING)).compare(c(square(QUEEN)), TRUMP_NONE), Ordering::Greater);
        assert_eq!(c(square(QUEEN)).compare(c(square(JACK)), TRUMP_NONE), Ordering::Greater);
        assert_eq!(c(square(JACK)).compare(c(square(2)), TRUMP_NONE), Ordering::Greater);
        // Mais la valeur prime : carré de valets (200) > carré d'as (100) à l'atout couleur.
        assert_eq!(c(square(JACK)).compare(c(square(ACE)), 0), Ordering::Greater);
        assert_eq!(c(square(ACE)).compare(c(square(JACK)), TRUMP_NONE), Ordering::Greater);
        // Hauteur naturelle : tierce au valet (9 10 V) > tierce au 10 (8 9 10).
        assert_eq!(c(run(Suit::Spades, 3, JACK)).compare(c(run(Suit::Hearts, 3, TEN)), TRUMP_NONE), Ordering::Greater);
        // Suite d'atout à hauteur égale.
        assert_eq!(c(run(Suit::Clubs, 3, KING)).compare(c(run(Suit::Hearts, 3, KING)), 3), Ordering::Greater);
        assert_eq!(c(run(Suit::Clubs, 3, KING)).compare(c(run(Suit::Hearts, 3, KING)), TRUMP_ALL), Ordering::Equal);
        // L'annonce d'une main est sa meilleure combinaison. Carré de 9 et cent au roi
        // (9 10 V D R ♦) : le carré, à 150 à l'atout couleur, et encore en SA, où il ne vaut
        // plus que 100 mais bat le cent.
        let h = hand(&[2, 10, 18, 26, 19, 20, 21, 22]);
        assert_eq!(combinations(h).iter().collect::<Vec<_>>(), vec![run(Suit::Diamonds, 5, KING).unwrap(), square(2).unwrap()]);
        assert_eq!(best(h, 0), square(2));
        assert_eq!(best(h, TRUMP_NONE), square(2));
        assert_eq!(square(2).unwrap().points(TRUMP_NONE), 100);
        assert_eq!(best(hand(&[0, 2, 4, 6, 9, 13, 17, 29]), 0), None);
    }

    // ---- Phase de déclaration (ANN-03) ----

    use crate::bid_schema::{step_v2, IllegalAction};
    use crate::ruleset::{Options, Profile, Ruleset, RulesetId};
    use crate::state::Contract;

    fn house(announcements: bool) -> RulesetId {
        let options = Options { announcements, ..Options::defaults(Profile::HouseCoinche) };
        Ruleset::check(Profile::HouseCoinche, options).unwrap().id()
    }

    /// Jeu qui commence : contrat de 80 de Nord, donneur Ouest, Nord entame.
    fn playing(hands: [CardSet; 4], trump: u8, ruleset: RulesetId) -> GameState {
        let mut s = GameState::new(3, hands);
        s.ruleset = ruleset;
        s.phase = Phase::Playing;
        s.contract = Contract { trump, value: 8, team: 0, coinche: 0 };
        s.last_bidder = 0;
        s.trick_lead = s.first_trick_leader();
        s.current_player = s.trick_lead;
        s
    }

    fn first_card(s: &GameState) -> u8 {
        s.legal_actions().trailing_zeros() as u8
    }

    /// Applique par `step_v2` l'action que `choose` tire de la position.
    fn act(s: &mut GameState, choose: fn(&GameState) -> u8) -> Result<(), IllegalAction> {
        let action = choose(s);
        step_v2(s, action)
    }

    #[test]
    fn declaration_codes_round_trip() {
        let mut every = Vec::new();
        for suit in ALL_SUITS {
            for len in 3..=8u8 {
                for high in len - 1..8 {
                    every.push(Combination::Run { suit, len, top: ENGINE_RANK[high as usize] });
                }
            }
        }
        every.extend((2..8).map(|rank| Combination::Square { rank }));
        assert_eq!(every.len(), 4 * 21 + 6);
        let mut codes = std::collections::HashSet::new();
        for c in every {
            let code = encode(c);
            assert!(codes.insert(code), "{c:?}");
            assert!(code != PENDING && code != NOTHING && code < NATURE_BASE, "{c:?}");
            assert_eq!(decode(code), Declaration::Known(c));
            assert_eq!(decode(NATURE_BASE + c.nature() as u8), Declaration::Nature(c.nature()));
        }
        assert_eq!(decode(PENDING), Declaration::Pending);
        assert_eq!(decode(NOTHING), Declaration::Nothing);
    }

    /// T07 : déclaration avant la première carte, masque exact (la meilleure ou rien),
    /// nature seule pour les autres, résolution et révélation à la fin du premier pli.
    /// Nord : carré de valets et tierce 7-8-9 à pique. Est : tierce 7-8-9 à carreau.
    /// Sud : tierce 7-8-9 à trèfle. Ouest : rien.
    fn t07_hands() -> [CardSet; 4] {
        let c = |suit: u8, rank: u8| make_card(Suit::from_u8(suit), rank);
        let north = hand(&[c(0, 3), c(1, 3), c(2, 3), c(3, 3), c(0, 0), c(0, 1), c(0, 2), c(3, 7)]);
        let east = hand(&[c(2, 0), c(2, 1), c(2, 2), c(1, 0), c(1, 1), c(3, 4), c(3, 5), c(2, 7)]);
        let south = hand(&[c(3, 0), c(3, 1), c(3, 2), c(1, 2), c(1, 6), c(1, 4), c(0, 7), c(0, 6)]);
        [north, east, south, ALL_CARDS & !(north | east | south)]
    }

    #[test]
    fn a_first_trick_with_announcements() {
        let mut s = playing(t07_hands(), 1, house(true));

        // Nord : « pas d'annonce » ou son carré, pas sa tierce ; une carte est refusée.
        assert!(s.awaiting_declaration());
        assert_eq!(declaration_mask(&s), 0b101, "tierce en 0, carré en 1");
        let before = s;
        assert!(matches!(act(&mut s, first_card), Err(IllegalAction::Declaration(_))));
        assert!(matches!(step_v2(&mut s, ANNOUNCE), Err(IllegalAction::Declaration(_))));
        assert!(s == before, "une action refusée ne change rien");
        step_v2(&mut s, ANNOUNCE + 1).unwrap();
        assert_eq!(s.declaration(0), Declaration::Known(Combination::Square { rank: JACK }));
        assert!(!s.awaiting_declaration());
        act(&mut s, first_card).unwrap();

        // Est et Sud annoncent leur tierce, Ouest ne peut que dire « pas d'annonce ».
        for _ in 0..2 {
            assert_eq!(declaration_mask(&s), 0b11);
            act(&mut s, default_declaration).unwrap();
            act(&mut s, first_card).unwrap();
        }
        assert_eq!(declaration_mask(&s), 0b1);
        assert_eq!(default_declaration(&s), NO_ANNOUNCEMENT);
        step_v2(&mut s, NO_ANNOUNCEMENT).unwrap();

        // Avant la résolution, chacun ne voit des autres que la nature.
        let seen_by_east = crate::agent::masked_view(&s, 1, None);
        assert_eq!(seen_by_east.declaration(0), Declaration::Nature(Nature::Carre));
        assert_eq!(seen_by_east.declaration(2), Declaration::Nature(Nature::Tierce));
        assert_eq!(seen_by_east.declaration(3), Declaration::Nothing);
        assert!(matches!(seen_by_east.declaration(1), Declaration::Known(_)));
        assert_eq!(s.retained_announcements(), Attribution::default(), "rien de résolu");

        // Fin du premier pli : Nord-Sud a la meilleure annonce et valide les deux siennes.
        act(&mut s, first_card).unwrap();
        assert!(s.announcements_resolved());
        let clubs = Combination::Run { suit: Suit::Clubs, len: 3, top: 2 };
        assert_eq!(s.declaration(0), Declaration::Known(Combination::Square { rank: JACK }));
        assert_eq!(s.declaration(1), Declaration::Nature(Nature::Tierce));
        assert_eq!(s.declaration(2), Declaration::Known(clubs));
        assert_eq!(s.declaration(3), Declaration::Nothing);
        let retained = s.retained_announcements();
        assert_eq!(retained.retained, [true, false, true, false]);
        assert_eq!(retained.points, [220, 0]);
        // L'état ne contient plus que de l'information publique : rien à masquer.
        for viewer in 0..4 {
            assert_eq!(crate::agent::masked_view(&s, viewer, None).declarations, s.declarations);
        }
    }

    /// Hors profil à annonces, aucune déclaration n'est attendue ni possible, et l'état
    /// des déclarations reste nul.
    #[test]
    fn no_declaration_without_announcements() {
        use rand::{rngs::StdRng, SeedableRng};
        let mut rng = StdRng::seed_from_u64(3);
        for ruleset in [RulesetId::UPSTREAM_LEGACY, house(false)] {
            for _ in 0..200 {
                let hands = GameState::deal_random(0, &mut rng).hands;
                let mut s = playing(hands, 2, ruleset);
                assert!(matches!(step_v2(&mut s, NO_ANNOUNCEMENT), Err(IllegalAction::NotACard(_))));
                while !s.is_terminal() {
                    assert!(!s.awaiting_declaration());
                    assert_eq!(declaration_mask(&s), 0);
                    act(&mut s, first_card).unwrap();
                }
                assert_eq!(s.declarations, [0; 4]);
                assert_eq!(s.retained_announcements(), Attribution::default());
            }
        }
    }

    /// Propriétés sur des donnes aléatoires, dans les six modes : chacun déclare une fois,
    /// avant sa première carte ; la résolution est l'attribution des annonces déclarées ;
    /// la donne se joue en entier (32 cartes, 162 points, 252 sur un capot).
    #[test]
    fn random_deals_with_declarations() {
        use rand::{rngs::StdRng, Rng, SeedableRng};
        let mut rng = StdRng::seed_from_u64(0xA303);
        let ruleset = house(true);
        let mut resolved_with_announcements = 0;
        for deal in 0..3000 {
            let hands = GameState::deal_random(0, &mut rng).hands;
            let trump = (deal % 6) as u8;
            let mut s = playing(hands, trump, ruleset);
            let mut declared = [None; 4];
            let mut asked = [0; 4];
            let mut cards = 0;
            while !s.is_terminal() {
                let seat = s.current_player as usize;
                if s.awaiting_declaration() {
                    asked[seat] += 1;
                    let mask = declaration_mask(&s);
                    assert!(mask & 1 == 1);
                    let choices: Vec<u8> = (0..5).filter(|k| mask & 1 << k != 0).collect();
                    let k = choices[rng.gen_range(0..choices.len())];
                    step_v2(&mut s, NO_ANNOUNCEMENT + k).unwrap();
                    if k > 0 {
                        let c = combinations(hands[seat]).iter().nth(k as usize - 1).unwrap();
                        assert_eq!(c.compare(best(hands[seat], trump).unwrap(), trump), Ordering::Equal);
                        declared[seat] = Some(c);
                    }
                    continue;
                }
                let legal = s.legal_actions();
                let options: Vec<u8> = (0..32).filter(|c| legal & 1 << c != 0).collect();
                step_v2(&mut s, options[rng.gen_range(0..options.len())]).unwrap();
                cards += 1;
                if cards == 4 {
                    assert_eq!(asked, [1; 4], "une déclaration par siège au premier pli");
                    let expected = attribute(declared, trump);
                    assert_eq!(s.retained_announcements(), expected);
                    for seat in 0..4 {
                        let got = s.declaration(seat as u8);
                        match declared[seat] {
                            None => assert_eq!(got, Declaration::Nothing),
                            Some(c) if expected.retained[seat] => assert_eq!(got, Declaration::Known(c)),
                            Some(c) => assert_eq!(got, Declaration::Nature(c.nature())),
                        }
                    }
                    if expected.points != [0, 0] {
                        resolved_with_announcements += 1;
                    }
                }
            }
            assert_eq!(cards, 32);
            let capot = s.tricks_won.contains(&8);
            assert_eq!(s.points[0] as u16 + s.points[1] as u16, if capot { 252 } else { 162 });
            assert_eq!(asked, [1; 4]);
        }
        assert!(resolved_with_announcements > 300, "{resolved_with_announcements}");
    }

    /// ANN-04 : le score d'une donne jouée compte les annonces retenues (le A du §7.1) ;
    /// celles du preneur sont perdues s'il chute, celles de la défense s'il réussit un
    /// contrat coinché (ARB-05 a).
    #[test]
    fn played_deals_score_their_retained_announcements() {
        use crate::scoring::{score_deal, DealOutcome};
        use crate::ruleset::ScoringPolicy;
        use rand::{rngs::StdRng, Rng, SeedableRng};
        let mut rng = StdRng::seed_from_u64(0xA404);
        let ruleset = house(true);
        let (mut taker_lost, mut taker_counted, mut defense_counted) = (0, 0, 0);
        for deal in 0..3000 {
            let hands = GameState::deal_random(0, &mut rng).hands;
            let mut s = playing(hands, (deal % 6) as u8, ruleset);
            s.contract.value = rng.gen_range(8..=12);
            s.contract.coinche = rng.gen_range(0..3);
            s.contract.team = rng.gen_range(0..2);
            while !s.is_terminal() {
                if s.awaiting_declaration() {
                    act(&mut s, default_declaration).unwrap();
                    continue;
                }
                let legal = s.legal_actions();
                let options: Vec<u8> = (0..32).filter(|c| legal & 1 << c != 0).collect();
                step_v2(&mut s, options[rng.gen_range(0..options.len())]).unwrap();
            }
            let retained = s.retained_announcements().points.map(|p| p as i16);
            let outcome = DealOutcome::from_state(&s);
            assert_eq!(outcome.announcements, retained);
            let b = s.deal_breakdown().unwrap();
            assert_eq!(b, score_deal(ScoringPolicy::Coinche, &outcome).unwrap());
            let taker = s.contract.team as usize;
            let defense = 1 - taker;
            if !b.made {
                // Chute : T = B_T, les annonces du preneur ne sont ni comptées ni transférées.
                assert_eq!((b.announcements[taker], b.credited[taker]), (0, b.belote[taker]));
                assert_eq!(b.announcements[defense], retained[defense]);
                taker_lost += usize::from(retained[taker] > 0);
            } else {
                assert_eq!(b.announcements[taker], retained[taker]);
                taker_counted += usize::from(retained[taker] > 0);
                if s.contract.coinche == 0 {
                    assert_eq!(b.announcements[defense], retained[defense]);
                    defense_counted += usize::from(retained[defense] > 0);
                } else {
                    assert_eq!(b.announcements[defense], 0, "ARB-05 a");
                }
            }
        }
        assert!(taker_lost > 50 && taker_counted > 50 && defense_counted > 20, "{taker_lost} {taker_counted} {defense_counted}");
    }

    // ---- Bots et recherche (ANN-05) ----

    /// Le premier pli du scénario T07, chacun déclarant sa meilleure annonce et jouant sa
    /// plus petite carte légale, arrêté quand `stop` le dit.
    fn t07_until(stop: impl Fn(&GameState) -> bool) -> GameState {
        let mut s = playing(t07_hands(), 1, house(true));
        while !stop(&s) {
            if s.awaiting_declaration() {
                act(&mut s, default_declaration).unwrap();
            } else {
                act(&mut s, first_card).unwrap();
            }
        }
        s
    }

    /// Les mondes tirés après la révélation d'un carré et d'une suite les respectent : les
    /// cartes encore en main d'une annonce retenue restent chez son auteur, pour les trois
    /// déterminisations, la source uniforme et le filtre des mondes.
    #[test]
    fn sampled_worlds_respect_revealed_announcements() {
        use crate::search::determinize::{determinize, determinize_greedy, determinize_weighted};
        use crate::worlds::{retain_valid, UniformWorldSource, WorldSource};
        use rand::{rngs::StdRng, SeedableRng};
        let s = t07_until(|s| s.tricks_won[0] + s.tricks_won[1] == 1);
        let jacks = Combination::Square { rank: JACK }.cards() & !s.played_cards;
        let clubs = Combination::Run { suit: Suit::Clubs, len: 3, top: 2 }.cards() & !s.played_cards;
        assert_eq!((jacks.count_ones(), clubs.count_ones()), (4, 3), "rien de révélé n'est encore joué");

        // Est regarde : Nord et Sud lui sont cachés, sauf ce que les annonces ont montré.
        let view = crate::agent::masked_view(&s, 1, None);
        let respects = |hands: &[CardSet; 4]| hands[0] & jacks == jacks && hands[2] & clubs == clubs;
        let mut rng = StdRng::seed_from_u64(5);
        let weights = [[1.0f32; 32]; 4];
        for _ in 0..300 {
            for world in [
                determinize(&view, 1, &mut rng),
                determinize_greedy(&view, 1, &mut rng),
                determinize_weighted(&view, 1, &weights, &mut rng),
            ] {
                let world = world.expect("un monde existe");
                assert!(respects(&world.hands), "{:?}", world.hands);
            }
        }
        let worlds = UniformWorldSource.worlds(&view, 1, 300, &mut rng).unwrap();
        assert_eq!(worlds.len(), 300);
        assert!(worlds.iter().all(respects));

        // Un monde qui donne un valet révélé à Ouest est rejeté.
        let mut wrong = s.hands;
        let jack = jacks & jacks.wrapping_neg();
        let swap = wrong[3] & wrong[3].wrapping_neg();
        wrong[0] = wrong[0] & !jack | swap;
        wrong[3] = wrong[3] & !swap | jack;
        assert_eq!(retain_valid(vec![s.hands, wrong], &view, 1), vec![s.hands]);
    }

    /// Le score des mondes de la recherche compte les annonces : retenues après la
    /// résolution ; pendant le premier pli, l'attribution des déclarations du monde (qui n'a
    /// pas déclaré annonce sa meilleure, une nature sans combinaison dans la main du monde
    /// vaut la plus faible de cette nature).
    #[test]
    fn search_worlds_count_announcements() {
        // Résolu : les annonces retenues, quel que soit le monde.
        let resolved = t07_until(|s| s.tricks_won[0] + s.tricks_won[1] == 1);
        assert_eq!(world_announcements(&resolved), [220, 0]);
        let mut shuffled = resolved;
        shuffled.hands.swap(0, 3);
        assert_eq!(world_announcements(&shuffled), [220, 0]);

        // Nord a annoncé et joué ; Est, Sud et Ouest annonceront leur meilleure : Nord-Sud
        // l'emporte avec le carré.
        let s = t07_until(|s| s.current_player == 1);
        assert_eq!(s.declaration(1), Declaration::Pending);
        assert_eq!(world_announcements(&s), [220, 0]);

        // Vu d'Est, Nord n'a qu'une nature. Dans un monde où Nord n'a pas de carré, son
        // annonce vaut le plus faible (dame, 100) ; Ouest, avec la main de Nord, annonce le
        // carré de valets : Est-Ouest l'emporte et garde aussi la tierce d'Est.
        let mut world = crate::agent::masked_view(&s, 1, None);
        assert_eq!(world.declaration(0), Declaration::Nature(Nature::Carre));
        let north_rest = s.hands[0];
        world.hands[0] = s.hands[3];
        world.hands[3] = north_rest | card_to_bit(s.current_trick[0]);
        assert_eq!(world_announcements(&world), [0, 220]);
        assert_eq!(weakest(Nature::Carre, 1), Combination::Square { rank: 4 });

        // Hors profil à annonces : rien.
        let mut legacy = s;
        legacy.ruleset = RulesetId::UPSTREAM_LEGACY;
        assert_eq!(world_announcements(&legacy), [0, 0]);
    }
}
