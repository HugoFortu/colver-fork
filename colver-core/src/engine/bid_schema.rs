//! Schéma d'actions d'enchères v2 (ACT-01, cahier AI-02) et masque élargi.
//!
//! **Un seul espace pour toutes les variantes de coinche et de contrée** : 69 actions.
//! Les 43 premières sont exactement celles de Colver (`bidding.rs`, schéma v1) et gardent
//! leurs indices ; les nouvelles formes s'ajoutent à la suite.
//!
//! | Indices | Action |
//! |---|---|
//! | 0 | passe |
//! | 1–36 | points 80–160 à une couleur : `1 + 4 × montant + couleur` (montant 0 = 80 … 8 = 160 ; ♠ ♥ ♦ ♣) |
//! | 37–40 | capot à une couleur (♠ ♥ ♦ ♣) |
//! | 41 | coinche |
//! | 42 | surcoinche |
//! | 43–51 | points 80–160 à tout-atout |
//! | 52–60 | points 80–160 à sans-atout |
//! | 61, 62 | capot à tout-atout, à sans-atout |
//! | 63–66 | générale à une couleur (♠ ♥ ♦ ♣) |
//! | 67, 68 | générale à tout-atout, à sans-atout |
//!
//! Le masque d'une position ([`legal_bid_mask`]) est l'intersection de trois choses :
//! ce que l'état permet (enchère strictement supérieure, coinche d'un adversaire…), ce que
//! le **profil** connaît ([`BidMask::for_rules`] : TA/SA et générale selon les options) et
//! ce que le **moteur** sait jouer ([`ENGINE_SUPPORTED`]). Le moteur ne joue encore ni
//! tout-atout, ni sans-atout, ni générale : ces bits restent à zéro jusqu'à TRU-01 et
//! GEN-01, même pour un profil qui les autorise. Sous `upstream_legacy`, les 43 bits bas
//! sont exactement l'ancien masque `bidding::legal_bids`.
//!
//! La belote classique n'a pas de phase d'enchères : sa prise aura son propre espace
//! (CLA-01), et ce masque est vide pour elle. Les annonces (suites, carrés) non plus ne
//! sont pas des enchères.

use crate::bidding::{self, BID_COINCHE, BID_PASS, BID_SURCOINCHE, NUM_BID_ACTIONS};
use crate::ruleset::{BiddingPolicy, ContractKinds, DealRules, TrumpModes};
use crate::state::{GameState, Phase};

/// Version de l'espace d'actions d'enchères historique (43 actions).
pub const BID_ACTION_SCHEMA_V1: u32 = 1;
/// Version de cet espace (69 actions).
pub const BID_ACTION_SCHEMA_V2: u32 = 2;
/// Nombre d'actions d'enchères du schéma v2.
pub const NUM_BID_ACTIONS_V2: usize = 69;

/// Premier indice de chaque bloc ajouté par le schéma v2.
const POINTS_ALL_TRUMP: u8 = 43;
const POINTS_NO_TRUMP: u8 = 52;
const CAPOT_ALL_TRUMP: u8 = 61;
const CAPOT_NO_TRUMP: u8 = 62;
const GENERALE_SUIT: u8 = 63;
const GENERALE_ALL_TRUMP: u8 = 67;
const GENERALE_NO_TRUMP: u8 = 68;

/// Mode d'atout d'une enchère.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BidMode {
    /// Atout à une couleur, 0–3 (♠ ♥ ♦ ♣).
    Suit(u8),
    AllTrump,
    NoTrump,
}

impl BidMode {
    pub const ALL: [BidMode; 6] =
        [BidMode::Suit(0), BidMode::Suit(1), BidMode::Suit(2), BidMode::Suit(3), BidMode::AllTrump, BidMode::NoTrump];
}

/// Une action d'enchère du schéma v2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BidAction {
    Pass,
    /// Contrat chiffré ; `value` en dizaines de points, 8 (80) à 16 (160).
    Points { value: u8, mode: BidMode },
    Capot { mode: BidMode },
    Generale { mode: BidMode },
    Coinche,
    Surcoinche,
}

impl BidAction {
    /// Indice v2 (0–68). Les actions connues du schéma v1 gardent leur indice historique.
    /// `None` pour un montant hors de 80–160 ou une couleur hors de 0–3.
    pub fn index(self) -> Option<u8> {
        let points_step = |value: u8| (8..=16).contains(&value).then(|| value - 8);
        Some(match self {
            BidAction::Pass => BID_PASS,
            BidAction::Coinche => BID_COINCHE,
            BidAction::Surcoinche => BID_SURCOINCHE,
            BidAction::Points { value, mode } => {
                let step = points_step(value)?;
                match mode {
                    BidMode::Suit(s) if s < 4 => bidding::encode_bid(value, s),
                    BidMode::Suit(_) => return None,
                    BidMode::AllTrump => POINTS_ALL_TRUMP + step,
                    BidMode::NoTrump => POINTS_NO_TRUMP + step,
                }
            }
            BidAction::Capot { mode } => match mode {
                BidMode::Suit(s) if s < 4 => bidding::encode_bid(25, s),
                BidMode::Suit(_) => return None,
                BidMode::AllTrump => CAPOT_ALL_TRUMP,
                BidMode::NoTrump => CAPOT_NO_TRUMP,
            },
            BidAction::Generale { mode } => match mode {
                BidMode::Suit(s) if s < 4 => GENERALE_SUIT + s,
                BidMode::Suit(_) => return None,
                BidMode::AllTrump => GENERALE_ALL_TRUMP,
                BidMode::NoTrump => GENERALE_NO_TRUMP,
            },
        })
    }

    /// Action d'un indice v2, `None` hors de 0–68.
    pub fn from_index(index: u8) -> Option<BidAction> {
        Some(match index {
            BID_PASS => BidAction::Pass,
            BID_COINCHE => BidAction::Coinche,
            BID_SURCOINCHE => BidAction::Surcoinche,
            1..=40 => {
                let (value, suit) = bidding::decode_bid(index);
                if value == 25 {
                    BidAction::Capot { mode: BidMode::Suit(suit) }
                } else {
                    BidAction::Points { value, mode: BidMode::Suit(suit) }
                }
            }
            43..=51 => BidAction::Points { value: 8 + index - POINTS_ALL_TRUMP, mode: BidMode::AllTrump },
            52..=60 => BidAction::Points { value: 8 + index - POINTS_NO_TRUMP, mode: BidMode::NoTrump },
            CAPOT_ALL_TRUMP => BidAction::Capot { mode: BidMode::AllTrump },
            CAPOT_NO_TRUMP => BidAction::Capot { mode: BidMode::NoTrump },
            63..=66 => BidAction::Generale { mode: BidMode::Suit(index - GENERALE_SUIT) },
            GENERALE_ALL_TRUMP => BidAction::Generale { mode: BidMode::AllTrump },
            GENERALE_NO_TRUMP => BidAction::Generale { mode: BidMode::NoTrump },
            _ => return None,
        })
    }

    /// Mode d'atout de l'action, s'il y en a un.
    pub fn mode(self) -> Option<BidMode> {
        match self {
            BidAction::Points { mode, .. } | BidAction::Capot { mode } | BidAction::Generale { mode } => Some(mode),
            BidAction::Pass | BidAction::Coinche | BidAction::Surcoinche => None,
        }
    }
}

/// Masque d'actions d'enchères du schéma v2 : bit `i` = action d'indice `i`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BidMask(pub u128);

/// Les 43 actions du schéma v1.
const V1_BITS: u128 = (1u128 << NUM_BID_ACTIONS) - 1;
/// Les 69 actions du schéma v2.
const V2_BITS: u128 = (1u128 << NUM_BID_ACTIONS_V2) - 1;

/// Ce que le moteur sait jouer aujourd'hui : les 43 actions historiques. TRU-01 ajoutera
/// tout-atout et sans-atout, GEN-01 la générale.
pub const ENGINE_SUPPORTED: BidMask = BidMask(V1_BITS);

impl BidMask {
    pub const EMPTY: BidMask = BidMask(0);

    pub fn contains(self, index: u8) -> bool {
        index < 128 && self.0 >> index & 1 == 1
    }

    pub fn count(self) -> u32 {
        self.0.count_ones()
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Indices présents, croissants.
    pub fn indices(self) -> impl Iterator<Item = u8> {
        (0..NUM_BID_ACTIONS_V2 as u8).filter(move |&i| self.contains(i))
    }

    /// Masque v2 d'un masque v1 (`bidding::legal_bids`) : mêmes bits.
    pub fn from_v1(mask: u64) -> BidMask {
        BidMask(u128::from(mask) & V1_BITS)
    }

    /// Masque v1, si aucune action hors du schéma v1 n'y figure.
    pub fn to_v1(self) -> Option<u64> {
        (self.0 & !V1_BITS == 0).then_some(self.0 as u64)
    }

    /// Actions que des règles de donne connaissent, indépendamment de l'état.
    pub fn for_rules(rules: &DealRules) -> BidMask {
        if rules.bidding == BiddingPolicy::ClassicTake {
            return BidMask::EMPTY;
        }
        let all_no = rules.trumps == TrumpModes::ColourAllNo;
        let generale = rules.contracts == ContractKinds::PointsCapotGenerale;
        let mut mask = V1_BITS;
        for index in NUM_BID_ACTIONS as u8..NUM_BID_ACTIONS_V2 as u8 {
            let action = BidAction::from_index(index).expect("indice du schéma v2");
            let mode_ok = matches!(action.mode(), Some(BidMode::Suit(_))) || all_no;
            let kind_ok = !matches!(action, BidAction::Generale { .. }) || generale;
            if mode_ok && kind_ok {
                mask |= 1u128 << index;
            }
        }
        BidMask(mask & V2_BITS)
    }
}

/// Actions d'enchères légales dans cette position, au schéma v2 : l'état, le profil et le
/// moteur doivent tous trois les permettre. Vide hors de la phase d'enchères.
pub fn legal_bid_mask(state: &GameState) -> BidMask {
    if state.phase != Phase::Bidding {
        return BidMask::EMPTY;
    }
    let rules = state
        .ruleset
        .rules()
        .unwrap_or_else(|| panic!("règles de la donne inconnues (id {})", state.ruleset.as_u8()));
    BidMask(BidMask::from_v1(bidding::legal_bids(state)).0 & BidMask::for_rules(rules).0 & ENGINE_SUPPORTED.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ruleset::{Options, Profile, Ruleset};
    use std::collections::HashSet;

    /// Toutes les actions du schéma, construites depuis les types : 9 montants × 6 modes,
    /// 6 capots, 6 générales, passe, coinche, surcoinche.
    fn every_action() -> Vec<BidAction> {
        let mut all = vec![BidAction::Pass, BidAction::Coinche, BidAction::Surcoinche];
        for mode in BidMode::ALL {
            all.extend((8..=16).map(|value| BidAction::Points { value, mode }));
            all.push(BidAction::Capot { mode });
            all.push(BidAction::Generale { mode });
        }
        all
    }

    #[test]
    fn indices_and_actions_are_a_bijection() {
        let all = every_action();
        assert_eq!(all.len(), NUM_BID_ACTIONS_V2);
        let mut seen = HashSet::new();
        for action in all {
            let index = action.index().expect("action du schéma");
            assert!((index as usize) < NUM_BID_ACTIONS_V2, "{action:?}");
            assert!(seen.insert(index), "{action:?} : indice {index} en double");
            assert_eq!(BidAction::from_index(index), Some(action));
        }
        for index in NUM_BID_ACTIONS_V2 as u8..=u8::MAX {
            assert_eq!(BidAction::from_index(index), None);
        }
        for bad in [
            BidAction::Points { value: 7, mode: BidMode::Suit(0) },
            BidAction::Points { value: 17, mode: BidMode::AllTrump },
            BidAction::Points { value: 25, mode: BidMode::Suit(1) },
            BidAction::Points { value: 10, mode: BidMode::Suit(4) },
            BidAction::Capot { mode: BidMode::Suit(4) },
            BidAction::Generale { mode: BidMode::Suit(9) },
        ] {
            assert_eq!(bad.index(), None, "{bad:?}");
        }
    }

    /// Les 43 indices historiques gardent leur sens : celui de `bidding.rs`.
    #[test]
    fn the_43_historical_indices_are_unchanged() {
        assert_eq!(BidAction::from_index(BID_PASS), Some(BidAction::Pass));
        assert_eq!(BidAction::from_index(BID_COINCHE), Some(BidAction::Coinche));
        assert_eq!(BidAction::from_index(BID_SURCOINCHE), Some(BidAction::Surcoinche));
        for index in 1..=40u8 {
            let (value, suit) = bidding::decode_bid(index);
            let expected = if value == 25 {
                BidAction::Capot { mode: BidMode::Suit(suit) }
            } else {
                BidAction::Points { value, mode: BidMode::Suit(suit) }
            };
            assert_eq!(BidAction::from_index(index), Some(expected));
        }
        // Repères du tableau du module.
        let at = |i| BidAction::from_index(i).unwrap();
        assert_eq!(at(43), BidAction::Points { value: 8, mode: BidMode::AllTrump });
        assert_eq!(at(51), BidAction::Points { value: 16, mode: BidMode::AllTrump });
        assert_eq!(at(52), BidAction::Points { value: 8, mode: BidMode::NoTrump });
        assert_eq!(at(60), BidAction::Points { value: 16, mode: BidMode::NoTrump });
        assert_eq!(at(61), BidAction::Capot { mode: BidMode::AllTrump });
        assert_eq!(at(62), BidAction::Capot { mode: BidMode::NoTrump });
        assert_eq!(at(63), BidAction::Generale { mode: BidMode::Suit(0) });
        assert_eq!(at(66), BidAction::Generale { mode: BidMode::Suit(3) });
        assert_eq!(at(67), BidAction::Generale { mode: BidMode::AllTrump });
        assert_eq!(at(68), BidAction::Generale { mode: BidMode::NoTrump });
    }

    /// Ce que chaque profil connaît, pour chaque combinaison d'options permise.
    #[test]
    fn each_profile_knows_exactly_its_forms() {
        let mut checked = 0;
        for profile in Profile::ALL {
            for bits in 0..8u8 {
                let options = Options {
                    announcements: bits & 1 != 0,
                    all_trump_no_trump: bits & 2 != 0,
                    generale: bits & 4 != 0,
                    ..Options::defaults(profile)
                };
                let Ok(ruleset) = Ruleset::check(profile, options) else { continue };
                let mask = BidMask::for_rules(ruleset.rules());
                let expected: Option<u32> = match profile {
                    Profile::HouseClassic | Profile::HouseClassicAnnouncements => None,
                    _ => Some(43 + 20 * u32::from(options.all_trump_no_trump) + if options.generale {
                        if options.all_trump_no_trump { 6 } else { 4 }
                    } else {
                        0
                    }),
                };
                match expected {
                    None => assert!(mask.is_empty(), "{profile} : la classique n'a pas d'enchères"),
                    Some(n) => {
                        assert_eq!(mask.count(), n, "{profile} {options:?}");
                        assert_eq!(mask.0 & V1_BITS, V1_BITS, "{profile} : les 43 actions historiques");
                    }
                }
                for index in mask.indices() {
                    let action = BidAction::from_index(index).unwrap();
                    if matches!(action.mode(), Some(BidMode::AllTrump | BidMode::NoTrump)) {
                        assert!(options.all_trump_no_trump, "{profile} {action:?}");
                    }
                    if matches!(action, BidAction::Generale { .. }) {
                        assert!(options.generale, "{profile} {action:?}");
                    }
                }
                checked += 1;
            }
        }
        assert_eq!(BidMask::for_rules(Ruleset::UPSTREAM_LEGACY.rules()), BidMask(V1_BITS));
        assert!(checked >= 12, "{checked}");
    }

    /// Sur des enchères aléatoires, dans les profils à enchères : le masque v2 vaut
    /// exactement l'ancien masque (le moteur ne joue encore ni TA/SA ni générale), n'est
    /// jamais vide, et se vide hors de la phase d'enchères.
    #[test]
    fn upstream_legacy_and_house_masks_equal_the_v1_mask() {
        use crate::ruleset::RulesetId;
        let mut seed = 0xAC7_0001u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let ids = [0u8, 8, 15, 16, 20].map(RulesetId::from_raw);
        let mut steps = 0;
        for deal in 0..3_000usize {
            let mut deck: Vec<u8> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| deck[p * 8..p * 8 + 8].iter().fold(0u32, |a, &c| a | 1 << c));
            let mut state = GameState::new((deal % 4) as u8, hands);
            state.ruleset = ids[deal % ids.len()];
            while state.phase == Phase::Bidding {
                let mask = legal_bid_mask(&state);
                assert_eq!(mask, BidMask::from_v1(bidding::legal_bids(&state)));
                assert_eq!(mask.to_v1(), Some(bidding::legal_bids(&state)));
                assert!(mask.contains(BID_PASS));
                // Une passe sur deux, pour que les enchères finissent.
                let pick = if next() % 2 == 0 { BID_PASS } else { mask.indices().nth(next() % mask.count() as usize).unwrap() };
                state.step(pick);
                steps += 1;
            }
            assert!(legal_bid_mask(&state).is_empty());
        }
        assert!(steps > 10_000, "{steps}");
    }

    #[test]
    fn masks_convert_to_and_from_v1() {
        assert_eq!(BidMask::from_v1(u64::MAX).count(), 43);
        assert_eq!(BidMask::from_v1(0b101).to_v1(), Some(0b101));
        assert_eq!(BidMask(1u128 << 50).to_v1(), None);
        assert!(!BidMask(1u128 << 68).contains(200));
    }
}
