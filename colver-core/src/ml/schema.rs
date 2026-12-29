//! Schémas d'observation et d'actions, par nom et par taille (ML-02).
//!
//! Un nom désigne un encodage figé : le changer, c'est créer un nouveau nom (`play_v3`), jamais
//! modifier l'ancien. Les espaces d'actions reprennent ceux du moteur, sans en déplacer un
//! indice.

use crate::announce::NUM_DECLARATION_ACTIONS;
use crate::bid_schema::NUM_BID_ACTIONS_V2;
use crate::card::NUM_CARDS;
use crate::classic::NUM_TAKE_ACTIONS;

/// Un encodage d'observation : nom stable et nombre de flottants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObsSchema {
    pub name: &'static str,
    pub dim: usize,
}

/// Un espace d'actions : nom stable et nombre d'actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionSchema {
    pub name: &'static str,
    pub size: usize,
}

/// Observation de jeu de la carte sous tous les profils ([`super::play_obs`]).
pub const PLAY_OBS_V2: ObsSchema = ObsSchema { name: "play_v2", dim: super::play_obs::DIM };

/// Les 32 cartes, indice moteur (`couleur × 8 + rang`).
pub const PLAY_CARDS: ActionSchema = ActionSchema { name: "play_cards_32", size: NUM_CARDS };
/// Enchères du schéma v2 (`bid_schema.rs`) : les 43 historiques, puis TA/SA et générale.
pub const BID_V2: ActionSchema = ActionSchema { name: "bid_v2", size: NUM_BID_ACTIONS_V2 };
/// Prise de la classique (`classic.rs`) : passer, prendre, choisir l'atout au second tour.
pub const TAKE: ActionSchema = ActionSchema { name: "take_v1", size: NUM_TAKE_ACTIONS };
/// Déclaration d'annonce au premier pli (`announce.rs`), indices 32 à 36.
pub const DECLARATION: ActionSchema = ActionSchema { name: "declaration_v1", size: NUM_DECLARATION_ACTIONS };

/// Observations connues des manifestes.
pub const OBS_SCHEMAS: [ObsSchema; 1] = [PLAY_OBS_V2];
/// Espaces d'actions connus des manifestes.
pub const ACTION_SCHEMAS: [ActionSchema; 4] = [PLAY_CARDS, BID_V2, TAKE, DECLARATION];

pub fn obs_schema(name: &str) -> Option<ObsSchema> {
    OBS_SCHEMAS.into_iter().find(|s| s.name == name)
}

pub fn action_schema(name: &str) -> Option<ActionSchema> {
    ACTION_SCHEMAS.into_iter().find(|s| s.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_sizes_match_the_engine() {
        assert_eq!(obs_schema("play_v2"), Some(PLAY_OBS_V2));
        assert_eq!(PLAY_OBS_V2.dim, 532);
        assert_eq!((PLAY_CARDS.size, BID_V2.size, TAKE.size, DECLARATION.size), (32, 69, 6, 5));
        for (i, a) in ACTION_SCHEMAS.iter().enumerate() {
            assert_eq!(action_schema(a.name), Some(*a));
            assert!(ACTION_SCHEMAS[i + 1..].iter().all(|b| b.name != a.name));
        }
        assert_eq!(obs_schema("play_v1"), None);
        assert_eq!(action_schema("bid_v1"), None);
    }
}
