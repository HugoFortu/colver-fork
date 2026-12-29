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

use crate::card::*;
use crate::state::TRUMP_NONE;
use std::cmp::Ordering;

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
}
