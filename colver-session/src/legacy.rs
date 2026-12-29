//! Conversion unique entre les types lisibles et les indices du moteur
//! (profil `upstream_legacy`).
//!
//! Le moteur code une carte par `couleur × 8 + rang` (0 à 31) et une enchère par
//! l'une de ses 43 actions (`colver_core::bidding`). Les deux espaces se
//! chevauchent : une action se convertit donc toujours avec sa nature
//! ([`LegacyAction::Bid`] ou [`LegacyAction::Card`]).
//!
//! Ce que le moteur historique ne sait pas représenter (TA, SA, générale, montant
//! hors grille) donne `None` : la session le refusera comme action illégale.

use colver_core::bidding::{
    decode_bid, encode_bid, BID_COINCHE, BID_PASS, BID_SURCOINCHE, NUM_BID_ACTIONS,
};
use colver_core::card::{self as core_card, NUM_CARDS};

use colver_core::announce::Combination;

use crate::types::{Action, Announcement, Card, Contract, Nature, Rank, Suit, Trump};

/// Valeur codée d'un capot dans le moteur (`Contract::value == 25`).
const CAPOT_VALUE: u8 = 25;

/// Action exprimée dans les indices du moteur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LegacyAction {
    /// Action d'enchères, 0 à 42.
    Bid(u8),
    /// Carte jouée, 0 à 31.
    Card(u8),
}

impl Card {
    /// Indice du moteur : `couleur × 8 + rang`.
    pub fn index(self) -> u8 {
        core_card::make_card(core_card::Suit::from_u8(self.suit.index()), self.rank.index())
    }

    pub fn from_index(index: u8) -> Option<Card> {
        if index as usize >= NUM_CARDS {
            return None;
        }
        Some(Card {
            suit: Suit::from_index(core_card::card_suit_u8(index))?,
            rank: Rank::from_index(core_card::card_rank(index))?,
        })
    }
}

impl Action {
    /// Action lisible correspondant à un indice du moteur, ou `None` hors plage.
    pub fn from_legacy(action: LegacyAction) -> Option<Action> {
        match action {
            LegacyAction::Card(index) => Some(Action::PlayCard {
                card: Card::from_index(index)?,
            }),
            LegacyAction::Bid(index) if index as usize >= NUM_BID_ACTIONS => None,
            LegacyAction::Bid(BID_PASS) => Some(Action::Pass),
            LegacyAction::Bid(BID_COINCHE) => Some(Action::Coinche),
            LegacyAction::Bid(BID_SURCOINCHE) => Some(Action::Surcoinche),
            LegacyAction::Bid(index) => {
                let (value, suit_index) = decode_bid(index);
                let trump = Trump::from(Suit::from_index(suit_index)?);
                let contract = if value == CAPOT_VALUE {
                    Contract::Capot { trump }
                } else {
                    Contract::Points {
                        value: u16::from(value) * 10,
                        trump,
                    }
                };
                Some(Action::Bid { contract })
            }
        }
    }

    /// Indice du moteur de cette action, ou `None` si `upstream_legacy` ne sait
    /// pas la représenter.
    pub fn to_legacy(self) -> Option<LegacyAction> {
        match self {
            Action::Pass => Some(LegacyAction::Bid(BID_PASS)),
            Action::Coinche => Some(LegacyAction::Bid(BID_COINCHE)),
            Action::Surcoinche => Some(LegacyAction::Bid(BID_SURCOINCHE)),
            Action::PlayCard { card } => Some(LegacyAction::Card(card.index())),
            Action::Announce { .. } | Action::NoAnnouncement | Action::Take | Action::ChooseTrump { .. } => None,
            Action::Bid { contract } => {
                let suit_index = contract.trump().suit()?.index();
                let value = match contract {
                    Contract::Points { value, .. } => {
                        if value % 10 != 0 || !(80..=160).contains(&value) {
                            return None;
                        }
                        (value / 10) as u8
                    }
                    Contract::Capot { .. } => CAPOT_VALUE,
                    Contract::Generale { .. } | Contract::Take { .. } => return None,
                };
                Some(LegacyAction::Bid(encode_bid(value, suit_index)))
            }
        }
    }
}

/// Contrat du moteur exprimé dans le schéma, ou `None` sans contrat (donne passée).
/// Passe par la même table que les enchères (schéma v2 : couleur, TA et SA, capot,
/// générale).
pub(crate) fn contract_from_engine(contract: &colver_core::state::Contract) -> Option<Contract> {
    use colver_core::bid_schema::{BidAction, BidMode};
    use colver_core::state::{TRUMP_ALL, TRUMP_NONE};
    if contract.value == 0 {
        return None;
    }
    if contract.is_take() {
        return Some(Contract::Take {
            trump: crate::types::Suit::from_index(contract.trump)?.into(),
        });
    }
    let mode = match contract.trump {
        s @ 0..=3 => BidMode::Suit(s),
        TRUMP_ALL => BidMode::AllTrump,
        TRUMP_NONE => BidMode::NoTrump,
        _ => return None,
    };
    let action = if contract.is_generale() {
        BidAction::Generale { mode }
    } else if contract.is_capot() {
        BidAction::Capot { mode }
    } else {
        BidAction::Points { value: contract.value, mode }
    };
    match Action::from_bid_index_v2(action.index()?)? {
        Action::Bid { contract } => Some(contract),
        _ => None,
    }
}

/// Annonce du schéma pour une combinaison du moteur.
pub(crate) fn announcement_from_engine(c: Combination) -> Option<Announcement> {
    Some(match c {
        Combination::Run { suit, len, top } => Announcement::Run {
            suit: Suit::from_index(suit as u8)?,
            length: len,
            high: Rank::from_index(top)?,
        },
        Combination::Square { rank } => Announcement::Square {
            rank: Rank::from_index(rank)?,
        },
    })
}

/// Combinaison du moteur pour une annonce du schéma. Elle n'est pas forcément possible :
/// la légalité se juge contre les combinaisons de la main.
pub(crate) fn announcement_to_engine(a: Announcement) -> Combination {
    match a {
        Announcement::Run { suit, length, high } => Combination::Run {
            suit: core_card::Suit::from_u8(suit.index()),
            len: length,
            top: high.index(),
        },
        Announcement::Square { rank } => Combination::Square { rank: rank.index() },
    }
}

/// Nature du schéma pour celle du moteur (même ordre).
pub(crate) fn nature_from_engine(n: colver_core::announce::Nature) -> Nature {
    Nature::ALL[n as usize]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn points(value: u16, trump: Trump) -> Action {
        Action::Bid {
            contract: Contract::Points { value, trump },
        }
    }

    #[test]
    fn cards_are_a_bijection_with_engine_indices() {
        let mut seen = HashSet::new();
        for index in 0..NUM_CARDS as u8 {
            let card = Card::from_index(index).expect("indice de carte valide");
            assert_eq!(card.index(), index);
            assert_eq!(card.to_string(), core_card::card_name(index), "même nom que le moteur");
            assert!(seen.insert(card));
        }
        for card in Card::all() {
            assert_eq!(Card::from_index(card.index()), Some(card));
        }
        for index in NUM_CARDS as u8..=u8::MAX {
            assert_eq!(Card::from_index(index), None);
        }
    }

    #[test]
    fn bid_actions_are_a_bijection_with_engine_indices() {
        let mut seen = HashSet::new();
        for index in 0..NUM_BID_ACTIONS as u8 {
            let action = Action::from_legacy(LegacyAction::Bid(index)).expect("action valide");
            assert_eq!(action.to_legacy(), Some(LegacyAction::Bid(index)), "{action:?}");
            assert!(seen.insert(action), "{action:?} en double");
            assert!(!matches!(action, Action::PlayCard { .. }));
        }
        assert_eq!(seen.len(), 43);
        for index in NUM_BID_ACTIONS as u8..=u8::MAX {
            assert_eq!(Action::from_legacy(LegacyAction::Bid(index)), None);
        }
    }

    #[test]
    fn play_actions_are_a_bijection_with_engine_indices() {
        for index in 0..NUM_CARDS as u8 {
            let action = Action::from_legacy(LegacyAction::Card(index)).expect("carte valide");
            assert_eq!(action.to_legacy(), Some(LegacyAction::Card(index)));
        }
        assert_eq!(Action::from_legacy(LegacyAction::Card(32)), None);
    }

    #[test]
    fn known_engine_indices() {
        let from = |i| Action::from_legacy(LegacyAction::Bid(i)).unwrap();
        assert_eq!(from(0), Action::Pass);
        assert_eq!(from(1), points(80, Trump::Spades));
        assert_eq!(from(2), points(80, Trump::Hearts));
        assert_eq!(from(36), points(160, Trump::Clubs));
        assert_eq!(
            from(37),
            Action::Bid {
                contract: Contract::Capot { trump: Trump::Spades }
            }
        );
        assert_eq!(
            from(40),
            Action::Bid {
                contract: Contract::Capot { trump: Trump::Clubs }
            }
        );
        assert_eq!(from(41), Action::Coinche);
        assert_eq!(from(42), Action::Surcoinche);
        assert_eq!(Card::from_index(3).unwrap().to_string(), "JS");
        assert_eq!(Card::from_index(11).unwrap().to_string(), "JH");
        assert_eq!(Card::from_index(31).unwrap().to_string(), "AC");
    }

    #[test]
    fn engine_contracts_convert_through_the_bid_table() {
        use colver_core::state::Contract as Core;
        let core = |value, trump| Core { trump, value, team: 0, coinche: 0 };
        assert_eq!(contract_from_engine(&core(0, 0)), None);
        assert_eq!(
            contract_from_engine(&core(10, 1)),
            Some(Contract::Points { value: 100, trump: Trump::Hearts })
        );
        assert_eq!(
            contract_from_engine(&core(25, 3)),
            Some(Contract::Capot { trump: Trump::Clubs })
        );
        assert_eq!(
            contract_from_engine(&core(colver_core::bidding::GENERALE_VALUE, 2)),
            Some(Contract::Generale { trump: Trump::Diamonds })
        );
        for index in 1..=40u8 {
            let (value, trump) = decode_bid(index);
            let expected = match Action::from_legacy(LegacyAction::Bid(index)) {
                Some(Action::Bid { contract }) => contract,
                other => panic!("{other:?}"),
            };
            assert_eq!(contract_from_engine(&core(value, trump)), Some(expected));
        }
    }

    #[test]
    fn actions_outside_upstream_legacy_are_not_representable() {
        let generale = Action::Bid {
            contract: Contract::Generale { trump: Trump::Hearts },
        };
        let capot_ta = Action::Bid {
            contract: Contract::Capot { trump: Trump::AllTrump },
        };
        for action in [
            points(100, Trump::AllTrump),
            points(100, Trump::NoTrump),
            points(70, Trump::Hearts),
            points(85, Trump::Hearts),
            points(170, Trump::Hearts),
            points(250, Trump::Hearts),
            points(0, Trump::Hearts),
            generale,
            capot_ta,
        ] {
            assert_eq!(action.to_legacy(), None, "{action:?}");
        }
    }
}
