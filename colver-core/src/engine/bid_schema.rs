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
//! ce que le **moteur** sait jouer ([`ENGINE_SUPPORTED`] : tout, depuis TRU-04). Une
//! enchère TA ou SA se juge comme une enchère à une couleur, au montant seul (BID-01 :
//! même montant interdit quel que soit le mode). Sous `upstream_legacy`, le masque est
//! exactement l'ancien masque `bidding::legal_bids`.
//!
//! Une action v2 s'applique par [`apply_bid`], qui la refuse si elle n'est pas dans le
//! masque. `GameState::step` et `GameState::legal_actions` restent au schéma v1 : ils ne
//! proposent jamais de générale.
//!
//! La belote classique n'a pas de phase d'enchères : sa prise aura son propre espace
//! (CLA-01), et ce masque est vide pour elle. Les annonces (suites, carrés) non plus ne
//! sont pas des enchères.

use crate::bidding::{self, BID_COINCHE, BID_PASS, BID_SURCOINCHE, NUM_BID_ACTIONS};
use std::fmt;
use crate::ruleset::{BiddingPolicy, ContractKinds, DealRules, TrumpModes};
use crate::state::{GameState, Phase, TRUMP_ALL, TRUMP_NONE};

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
    /// Atout du contrat (`Contract::trump`) : 0–3, `TRUMP_ALL` ou `TRUMP_NONE`.
    pub const fn trump(self) -> u8 {
        match self {
            BidMode::Suit(s) => s,
            BidMode::AllTrump => TRUMP_ALL,
            BidMode::NoTrump => TRUMP_NONE,
        }
    }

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

/// Les six générales (indices 63–68).
const GENERALE_BITS: u128 = 0b11_1111 << GENERALE_SUIT;
/// Les générales à une couleur (indices 63–66).
const GENERALE_SUIT_BITS: u128 = 0b1111 << GENERALE_SUIT;

/// Ce que le moteur sait jouer : les 69 actions, depuis TRU-04 (générale à une couleur
/// GEN-01, tout-atout et sans-atout TRU-01 à TRU-04).
pub const ENGINE_SUPPORTED: BidMask = BidMask(V2_BITS);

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
    let v1 = bidding::legal_bids(state);
    let mut by_state = BidMask::from_v1(v1).0;
    // TA et SA : aux montants permis pour une couleur (pique sert de témoin), capot
    // compris — la surenchère se juge au montant seul.
    for step in 0..9u8 {
        if v1 >> bidding::encode_bid(8 + step, 0) & 1 == 1 {
            by_state |= 1u128 << (POINTS_ALL_TRUMP + step) | 1u128 << (POINTS_NO_TRUMP + step);
        }
    }
    if v1 >> bidding::encode_bid(25, 0) & 1 == 1 {
        by_state |= 1u128 << CAPOT_ALL_TRUMP | 1u128 << CAPOT_NO_TRUMP;
    }
    if bidding::generale_open(state) {
        by_state |= GENERALE_BITS;
    }
    BidMask(by_state & BidMask::for_rules(rules).0 & ENGINE_SUPPORTED.0)
}

/// Action refusée par [`apply_bid`] : hors de la phase d'enchères, ou absente du masque
/// légal. L'état n'a pas changé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IllegalBid {
    pub index: u8,
}

impl fmt::Display for IllegalBid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "action d'enchère {} illégale dans cette position", self.index)
    }
}

impl std::error::Error for IllegalBid {}

/// Applique une action d'enchère du schéma v2 au joueur actif. Refusée, sans rien
/// changer, si elle n'est pas dans [`legal_bid_mask`].
pub fn apply_bid(state: &mut GameState, index: u8) -> Result<(), IllegalBid> {
    if !legal_bid_mask(state).contains(index) {
        return Err(IllegalBid { index });
    }
    match BidAction::from_index(index) {
        Some(BidAction::Generale { mode }) => bidding::apply_generale(state, mode.trump()),
        Some(BidAction::Points { value, mode: mode @ (BidMode::AllTrump | BidMode::NoTrump) }) => {
            bidding::apply_all_or_no_trump_bid(state, value, mode.trump())
        }
        Some(BidAction::Capot { mode: mode @ (BidMode::AllTrump | BidMode::NoTrump) }) => {
            bidding::apply_all_or_no_trump_bid(state, 25, mode.trump())
        }
        _ => bidding::apply_bid(state, index),
    }
    Ok(())
}

/// Action refusée par [`step_v2`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IllegalAction {
    Bid(IllegalBid),
    /// Déclaration d'annonce attendue (ANN-03) et action qui n'en est pas une légale.
    Declaration(crate::announce::IllegalDeclaration),
    /// Pendant le jeu, ni carte ni déclaration attendue.
    NotACard(u8),
    /// Prise de la classique (CLA-01) refusée.
    Take(crate::classic::IllegalTake),
}

impl fmt::Display for IllegalAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IllegalAction::Bid(e) => e.fmt(f),
            IllegalAction::Declaration(e) => e.fmt(f),
            IllegalAction::NotACard(index) => write!(f, "action {index} : ni carte ni déclaration attendue"),
            IllegalAction::Take(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for IllegalAction {}

/// Une action d'un joueur, quelle que soit la phase : enchère au schéma v2 (vérifiée par
/// [`apply_bid`]), déclaration d'annonce au premier pli (vérifiée par
/// [`crate::announce::apply_declaration`], exigée avant la première carte du joueur sous un
/// profil à annonces), ou carte (comme `GameState::step`). C'est ainsi que la boucle de
/// match et l'arène appliquent les décisions des joueurs depuis TRU-06. Sous
/// `upstream_legacy`, le masque v2 est l'ancien masque et aucune déclaration n'est
/// attendue : une action légale s'applique exactement comme par `step`.
pub fn step_v2(state: &mut GameState, action: u8) -> Result<(), IllegalAction> {
    match state.phase {
        Phase::Bidding => apply_bid(state, action).map_err(IllegalAction::Bid),
        Phase::Taking => crate::classic::apply_take(state, action).map_err(IllegalAction::Take),
        _ if state.awaiting_declaration() => {
            crate::announce::apply_declaration(state, action).map_err(IllegalAction::Declaration)
        }
        _ if action as usize >= crate::card::NUM_CARDS => Err(IllegalAction::NotACard(action)),
        _ => {
            state.step(action);
            Ok(())
        }
    }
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

    // ── GEN-01 : la générale ──

    use crate::ruleset::RulesetId;
    use crate::scoring::{ContractKind, DealOutcome, ScoredContract, Sweep};

    /// Profils à enchères : `upstream_legacy`, coinche sans option, coinche avec générale
    /// seule, coinche par défaut (TA/SA et générale), contrée sans option, contrée avec
    /// générale.
    const IDS: [u8; 6] = [0, 8, 12, 15, 16, 20];
    const W: u8 = 3;

    fn has_generale(id: RulesetId) -> bool {
        id.rules().unwrap().contracts == ContractKinds::PointsCapotGenerale
    }

    fn has_all_no(id: RulesetId) -> bool {
        id.rules().unwrap().trumps == TrumpModes::ColourAllNo
    }

    /// Générales que le profil connaît : à une couleur, plus TA et SA s'il les a.
    fn generale_bits(id: RulesetId) -> u128 {
        match (has_generale(id), has_all_no(id)) {
            (false, _) => 0,
            (true, false) => GENERALE_SUIT_BITS,
            (true, true) => GENERALE_BITS,
        }
    }

    /// Les 20 enchères chiffrées et capots à TA et SA (indices 43–62).
    const ALL_NO_POINTS_CAPOT: u128 = ((1u128 << 20) - 1) << POINTS_ALL_TRUMP;

    /// Donneur Ouest : Nord parle en premier. Mains fictives (une couleur chacun).
    fn opening(id: u8) -> GameState {
        let mut state = GameState::new(W, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
        state.ruleset = RulesetId::from_raw(id);
        state
    }

    fn bids(state: &mut GameState, indices: &[u8]) {
        for &i in indices {
            apply_bid(state, i).unwrap_or_else(|e| panic!("{e} (joueur {})", state.current_player));
        }
    }

    /// T05 : la générale n'est proposée que si le profil l'a, au-dessus de tout contrat
    /// capot compris ; à TA et SA seulement si le profil les a aussi (TRU-04).
    #[test]
    fn generale_is_offered_only_when_the_profile_has_it() {
        for id in IDS {
            let generale = generale_bits(RulesetId::from_raw(id));
            let all_no = if has_all_no(RulesetId::from_raw(id)) { ALL_NO_POINTS_CAPOT } else { 0 };
            let mut state = opening(id);
            assert_eq!(legal_bid_mask(&state), BidMask((1u128 << 41) - 1 | all_no | generale), "id {id} : ouverture");
            bids(&mut state, &[bidding::encode_bid(10, 1), bidding::encode_bid(25, 0)]); // 100 ♥, capot ♠
            let after_capot = BidMask(1 << BID_PASS | 1 << BID_COINCHE | generale);
            assert_eq!(legal_bid_mask(&state), after_capot, "id {id} : après un capot");
        }
    }

    #[test]
    fn generale_closes_bidding_and_its_declarer_leads() {
        for id in [12u8, 15, 20] {
            let mut state = opening(id);
            // Nord 100 ♥, Est capot ♠, Sud générale ♣.
            bids(&mut state, &[bidding::encode_bid(10, 1), bidding::encode_bid(25, 0), 66]);
            assert_eq!(state.phase, Phase::Playing, "id {id} : ARB-11");
            assert!(state.contract.is_generale());
            assert_eq!((state.contract.trump, state.contract.team, state.contract.coinche), (3, 0, 0));
            assert_eq!(state.last_bidder, 2);
            // ARB-07 : le déclarant entame, pas le joueur après le donneur (Nord).
            assert_eq!((state.trick_lead, state.current_player), (2, 2), "id {id}");
            assert!(legal_bid_mask(&state).is_empty());
            let contract = ScoredContract::from_state(&state);
            assert_eq!((contract.kind, contract.declarer, contract.team), (ContractKind::Generale, 2, 0));
        }
    }

    /// ARB-01 : après une coinche, le camp preneur accepte ou surcoinche, rien d'autre.
    #[test]
    fn no_generale_after_a_coinche() {
        let mut state = opening(15);
        bids(&mut state, &[bidding::encode_bid(8, 0), BID_COINCHE]); // Nord 80 ♠, Est coinche
        assert_eq!(state.current_player, 2);
        assert_eq!(legal_bid_mask(&state), BidMask(1 << BID_PASS | 1 << BID_SURCOINCHE));
        assert_eq!(apply_bid(&mut state, 63), Err(IllegalBid { index: 63 }));
    }

    /// Une action refusée ne change rien.
    #[test]
    fn refused_bids_change_nothing() {
        let cases: [(u8, &[u8]); 6] = [
            (0, &[63, 43, 61, 69, 200]),       // upstream_legacy : ni générale ni TA/SA
            (8, &[63, 66, 43]),                // coinche sans générale
            (12, &[43, 51, 52, 60, 61, 62, 67, 68]), // coinche avec générale, sans TA/SA
            (15, &[69, 127, 200]),             // hors du schéma
            (16, &[43, 52, 61, 62]),           // contrée : jamais de TA/SA (ARB-06)
            (20, &[67, 43]),                   // contrée : générale à une couleur seulement
        ];
        for (id, refused) in cases {
            let state = opening(id);
            for &index in refused {
                let mut copy = state;
                assert_eq!(apply_bid(&mut copy, index), Err(IllegalBid { index }), "id {id}");
                assert!(copy == state, "id {id}, action {index} : état modifié");
            }
        }
        let mut playing = opening(12);
        bids(&mut playing, &[63]);
        let before = playing;
        assert_eq!(apply_bid(&mut playing, BID_PASS), Err(IllegalBid { index: BID_PASS }));
        assert!(playing == before);
    }

    fn deal(state: &mut GameState, cards: &[u8]) {
        for &card in cards {
            assert!(state.legal_actions() & 1 << card != 0, "{} illégale pour {}", crate::card::card_name(card), state.current_player);
            state.step(card);
        }
        while state.phase == Phase::Playing {
            let legal = state.legal_actions();
            state.step(legal.trailing_zeros() as u8);
        }
    }

    /// T06 : huit plis du déclarant = générale réussie ; huit plis du camp dont un du
    /// partenaire = capot d'équipe, générale chutée.
    #[test]
    fn generale_needs_all_eight_tricks_by_the_declarer() {
        // Nord a les huit piques, annonce générale ♠ et entame.
        let mut state = opening(12);
        bids(&mut state, &[63]);
        assert_eq!(state.trick_lead, 0);
        deal(&mut state, &[]);
        let outcome = DealOutcome::from_state(&state);
        assert_eq!(outcome.sweep, Sweep::Player(0));
        assert!(outcome.generale_made());

        // Nord : sept piques (sans le 7) et l'as de cœur. Sud : 7 ♠ et sept carreaux.
        let hands = [
            0xFE | 1 << 15,
            0xF << 8 | 0xF << 24,
            1 | 0x7F << 16,
            0x7 << 12 | 1 << 23 | 0xF0 << 24,
        ];
        let mut state = GameState::new(W, hands);
        state.ruleset = RulesetId::from_raw(12);
        bids(&mut state, &[63]);
        // Pli 1 : A ♥, 7 ♥, Sud coupe du 7 ♠, D ♥. Pli 2 : Sud 7 ♦, A ♦, Nord coupe du 8 ♠, 7 ♣.
        deal(&mut state, &[15, 8, 0, 12, 16, 23, 1, 24]);
        assert_eq!(state.tricks_by_player(), [7, 0, 1, 0]);
        let outcome = DealOutcome::from_state(&state);
        assert_eq!(outcome.sweep, Sweep::Team(0));
        assert!(!outcome.generale_made(), "un pli du partenaire fait chuter la générale");

        // Le critère ne vaut que pour une générale annoncée.
        let mut capot = outcome;
        capot.contract.kind = ContractKind::Capot(250);
        capot.sweep = Sweep::Player(0);
        assert!(!capot.generale_made());
    }

    /// Enchères aléatoires au schéma v2, puis jeu jusqu'au bout. Le masque vaut l'ancien
    /// masque, plus, quand le profil les a et qu'aucune coinche n'est en cours, la générale
    /// et les enchères TA/SA à tout montant supérieur au dernier (TRU-04) ; après une générale, le déclarant entame ; la donne garde ses 32
    /// cartes et ses 162 points ; la générale est réussie si et seulement si le
    /// déclarant fait les huit plis.
    #[test]
    fn random_deals_with_the_v2_mask() {
        let mut seed = 0xAC7_0001u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let (mut steps, mut generales, mut made, mut all_no) = (0, 0, 0, 0);
        for n in 0..3_000usize {
            let mut deck: Vec<u8> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| deck[p * 8..p * 8 + 8].iter().fold(0u32, |a, &c| a | 1 << c));
            let id = RulesetId::from_raw(IDS[n % IDS.len()]);
            let mut state = GameState::new((n % 4) as u8, hands);
            state.ruleset = id;
            while state.phase == Phase::Bidding {
                let mask = legal_bid_mask(&state);
                let v1 = bidding::legal_bids(&state);
                let open = state.coinche_state == 0;
                let generale = has_generale(id) && open;
                let mut expected = BidMask::from_v1(v1).0 | if generale { generale_bits(id) } else { 0 };
                if has_all_no(id) && open {
                    // TA/SA : montant strictement supérieur à la dernière enchère, quel qu'en
                    // soit le mode ; capot tant qu'aucun capot n'est annoncé.
                    for step in 0..9u8 {
                        if 8 + step > state.last_bid_value {
                            expected |= 1u128 << (43 + step) | 1u128 << (52 + step);
                        }
                    }
                    if state.last_bid_value < 25 {
                        expected |= 1u128 << 61 | 1u128 << 62;
                    }
                }
                assert_eq!(mask, BidMask(expected), "id {}", id.as_u8());
                if !has_generale(id) && !has_all_no(id) {
                    assert_eq!(mask.to_v1(), Some(v1));
                }
                // Une passe sur deux, une générale de temps en temps.
                let pick = match next() % 20 {
                    0 if generale => {
                        let g = BidMask(mask.0 & GENERALE_BITS);
                        g.indices().nth(next() % g.count() as usize).unwrap()
                    }
                    k if k % 2 == 0 => BID_PASS,
                    _ => mask.indices().nth(next() % mask.count() as usize).unwrap(),
                };
                apply_bid(&mut state, pick).unwrap();
                steps += 1;
            }
            assert!(legal_bid_mask(&state).is_empty());
            if state.phase == Phase::Done {
                continue;
            }
            let declarer = state.last_bidder;
            assert_eq!(state.contract.trump, state.last_bid_suit);
            all_no += usize::from(state.contract.trump >= TRUMP_ALL);
            if state.contract.is_generale() {
                assert_eq!(state.trick_lead, declarer);
                generales += 1;
            }
            deal(&mut state, &[]);
            assert_eq!(state.hands, [0; 4]);
            let outcome = DealOutcome::from_state(&state);
            assert_eq!(outcome.trick_points[0] + outcome.trick_points[1], 162);
            assert_eq!(outcome.generale_made(), state.contract.is_generale() && state.tricks_by_player()[declarer as usize] == 8);
            made += usize::from(outcome.generale_made());
        }
        assert!(steps > 10_000, "{steps}");
        assert!(generales > 100, "{generales}");
        assert!(made < generales, "{made} / {generales}");
        assert!(all_no > 100, "{all_no}");
    }

    // ── TRU-04 : enchères à tout-atout et sans-atout ──

    /// Séquence mêlant couleur, TA, SA et capot : la surenchère se juge au montant seul.
    #[test]
    fn all_trump_and_no_trump_bids_follow_the_amount_rule() {
        let mut state = opening(15);
        bids(&mut state, &[bidding::encode_bid(8, 0)]); // Nord 80 ♠
        let mask = legal_bid_mask(&state);
        assert!(!mask.contains(43) && !mask.contains(52), "80 TA ou SA ne surenchérit pas 80 ♠");
        assert!(mask.contains(44) && mask.contains(53));
        bids(&mut state, &[44]); // Est 90 TA
        let mask = legal_bid_mask(&state);
        for same in [bidding::encode_bid(9, 1), 44, 53] {
            assert!(!mask.contains(same), "{same} : même montant, autre mode");
        }
        assert!(mask.contains(54) && mask.contains(bidding::encode_bid(10, 2)));
        bids(&mut state, &[54, bidding::encode_bid(11, 3)]); // Sud 100 SA, Ouest 110 ♣
        assert_eq!((state.last_bid_value, state.last_bid_suit, state.last_bidder), (11, 3, 3));
        bids(&mut state, &[61]); // Nord capot TA
        assert_eq!((state.last_bid_value, state.last_bid_suit), (25, TRUMP_ALL));
        let mask = legal_bid_mask(&state);
        assert_eq!(mask, BidMask(1 << BID_PASS | 1 << BID_COINCHE | GENERALE_BITS), "plus de capot, quel que soit le mode");
        bids(&mut state, &[BID_PASS, BID_PASS, BID_PASS]);
        assert_eq!(state.phase, Phase::Playing);
        assert_eq!((state.contract.trump, state.contract.value, state.contract.team, state.contract.coinche), (TRUMP_ALL, 25, 0, 0));
        assert_eq!(state.contract.contract_type(), crate::card::ContractType::AllTrump);
        assert_eq!((state.trick_lead, state.current_player), (0, 0), "entame après le donneur");
        assert_eq!(ScoredContract::from_state(&state).kind, ContractKind::Capot(250));
    }

    /// Un contrat SA se coinche et se surcoinche comme un autre (ARB-01).
    #[test]
    fn a_no_trump_contract_can_be_doubled() {
        let mut state = opening(15);
        bids(&mut state, &[52, BID_COINCHE]); // Nord 80 SA, Est coinche
        assert_eq!(state.current_player, 2);
        assert_eq!(legal_bid_mask(&state), BidMask(1 << BID_PASS | 1 << BID_SURCOINCHE));
        bids(&mut state, &[BID_PASS, BID_SURCOINCHE]); // Sud accepte, Nord surcoinche
        assert_eq!(state.phase, Phase::Playing);
        assert_eq!((state.contract.trump, state.contract.value, state.contract.team, state.contract.coinche), (TRUMP_NONE, 8, 0, 2));
    }

    /// Générale à TA ou SA : elle clôt les enchères et son déclarant entame.
    #[test]
    fn generale_at_all_trump_or_no_trump() {
        let mut state = opening(15);
        bids(&mut state, &[56, 67]); // Nord 120 SA, Est générale TA
        assert_eq!(state.phase, Phase::Playing);
        assert!(state.contract.is_generale());
        assert_eq!((state.contract.trump, state.contract.team, state.trick_lead), (TRUMP_ALL, 1, 1));

        let mut state = opening(15);
        bids(&mut state, &[68]); // Nord générale SA
        assert_eq!((state.contract.trump, state.trick_lead), (TRUMP_NONE, 0));
        assert_eq!(ScoredContract::from_state(&state).kind, ContractKind::Generale);
    }

    #[test]
    fn masks_convert_to_and_from_v1() {
        assert_eq!(BidMask::from_v1(u64::MAX).count(), 43);
        assert_eq!(BidMask::from_v1(0b101).to_v1(), Some(0b101));
        assert_eq!(BidMask(1u128 << 50).to_v1(), None);
        assert!(!BidMask(1u128 << 68).contains(200));
    }
}
