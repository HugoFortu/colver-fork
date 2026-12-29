//! Conversion entre les enchères lisibles et les indices du **schéma d'actions v2**
//! (`colver_core::bid_schema`, ACT-01) : 69 actions, dont les 43 premières sont celles
//! d'`upstream_legacy` avec les mêmes indices ([`crate::legacy`]). Cette table sert aux
//! masques et aux modèles ; le JSON de la session (`types.rs`) ne change pas.
//!
//! Le schéma décrit la forme : TA, SA et générale ont un indice même quand le profil de
//! la partie ne les autorise pas, ou que le moteur ne sait pas encore les jouer.

use colver_core::bid_schema::{BidAction, BidMode};

use crate::types::{Action, Contract, Trump};

fn mode(trump: Trump) -> BidMode {
    match trump.suit() {
        Some(suit) => BidMode::Suit(suit.index()),
        None if trump == Trump::AllTrump => BidMode::AllTrump,
        None => BidMode::NoTrump,
    }
}

fn trump(mode: BidMode) -> Option<Trump> {
    Some(match mode {
        BidMode::Suit(s) => Trump::from(crate::types::Suit::from_index(s)?),
        BidMode::AllTrump => Trump::AllTrump,
        BidMode::NoTrump => Trump::NoTrump,
    })
}

impl Action {
    /// Indice v2 (0–68) d'une action d'enchère ; `None` pour une carte ou un montant hors
    /// de 80–160 par 10.
    pub fn to_bid_index_v2(self) -> Option<u8> {
        let action = match self {
            Action::Pass => BidAction::Pass,
            Action::Coinche => BidAction::Coinche,
            Action::Surcoinche => BidAction::Surcoinche,
            Action::PlayCard { .. }
            | Action::Announce { .. }
            | Action::NoAnnouncement
            | Action::Take
            | Action::ChooseTrump { .. } => return None,
            Action::Bid { contract } => match contract {
                Contract::Points { value, trump } => {
                    if value % 10 != 0 || !(80..=160).contains(&value) {
                        return None;
                    }
                    BidAction::Points { value: (value / 10) as u8, mode: mode(trump) }
                }
                Contract::Capot { trump } => BidAction::Capot { mode: mode(trump) },
                Contract::Generale { trump } => BidAction::Generale { mode: mode(trump) },
                Contract::Take { .. } => return None,
            },
        };
        action.index()
    }

    /// Action d'un indice v2, `None` hors de 0–68.
    pub fn from_bid_index_v2(index: u8) -> Option<Action> {
        Some(match BidAction::from_index(index)? {
            BidAction::Pass => Action::Pass,
            BidAction::Coinche => Action::Coinche,
            BidAction::Surcoinche => Action::Surcoinche,
            BidAction::Points { value, mode } => {
                Action::Bid { contract: Contract::Points { value: u16::from(value) * 10, trump: trump(mode)? } }
            }
            BidAction::Capot { mode } => Action::Bid { contract: Contract::Capot { trump: trump(mode)? } },
            BidAction::Generale { mode } => Action::Bid { contract: Contract::Generale { trump: trump(mode)? } },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use colver_core::bid_schema::NUM_BID_ACTIONS_V2;
    use colver_core::bidding::NUM_BID_ACTIONS;

    use super::*;
    use crate::legacy::LegacyAction;

    #[test]
    fn bid_actions_are_a_bijection_with_v2_indices() {
        let mut seen = HashSet::new();
        for index in 0..NUM_BID_ACTIONS_V2 as u8 {
            let action = Action::from_bid_index_v2(index).expect("indice v2");
            assert_eq!(action.to_bid_index_v2(), Some(index), "{action:?}");
            assert!(seen.insert(action), "{action:?} en double");
        }
        assert_eq!(seen.len(), 69);
        for index in NUM_BID_ACTIONS_V2 as u8..=u8::MAX {
            assert_eq!(Action::from_bid_index_v2(index), None);
        }
        // Toutes les formes lisibles d'une enchère ont un indice.
        for trump in Trump::ALL {
            for value in (80..=160).step_by(10) {
                assert!(Action::Bid { contract: Contract::Points { value, trump } }.to_bid_index_v2().is_some());
            }
            assert!(Action::Bid { contract: Contract::Capot { trump } }.to_bid_index_v2().is_some());
            assert!(Action::Bid { contract: Contract::Generale { trump } }.to_bid_index_v2().is_some());
        }
        for value in [0, 70, 85, 170, 250] {
            let action = Action::Bid { contract: Contract::Points { value, trump: Trump::Hearts } };
            assert_eq!(action.to_bid_index_v2(), None, "{value}");
        }
    }

    /// Les deux tables s'accordent : un indice historique désigne la même action en v1
    /// et en v2, et ce que v1 ne représente pas a un indice v2 à partir de 43.
    #[test]
    fn v1_and_v2_agree_on_the_43_historical_indices() {
        for index in 0..NUM_BID_ACTIONS as u8 {
            let v1 = Action::from_legacy(LegacyAction::Bid(index));
            assert_eq!(Action::from_bid_index_v2(index), v1, "indice {index}");
        }
        for index in NUM_BID_ACTIONS as u8..NUM_BID_ACTIONS_V2 as u8 {
            let action = Action::from_bid_index_v2(index).unwrap();
            assert_eq!(action.to_legacy(), None, "{action:?} n'existe pas sous upstream_legacy");
        }
        let generale_sa = Action::Bid { contract: Contract::Generale { trump: Trump::NoTrump } };
        assert_eq!(generale_sa.to_bid_index_v2(), Some(68));
        let ta_80 = Action::Bid { contract: Contract::Points { value: 80, trump: Trump::AllTrump } };
        assert_eq!(ta_80.to_bid_index_v2(), Some(43));
    }
}
