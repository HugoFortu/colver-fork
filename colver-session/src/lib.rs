//! Contrat de session de colver-fork.
//!
//! Cette crate est la seule porte d'entrée « produit » vers le moteur : le backend
//! (via PyO3) et le futur module natif mobile l'utilisent, et aucun des deux ne
//! réimplémente une règle.
//!
//! [`Match`] (SES-02) est la partie validée : création à partir d'une graine,
//! actions légales, application d'une action avec révision attendue,
//! enchaînement des donnes et fin de match. Toute action est vérifiée avant de
//! toucher l'état.
//!
//! SES-01 pose le vocabulaire du schéma JSON versionné ([`SCHEMA_VERSION`]) :
//! cartes (`"JH"`), sièges (`"south"`), équipes (`"ns"`), phases, actions
//! (`{"type":"play_card","card":"JH"}`) et codes d'erreur stables. Les exemples de
//! référence vivent dans `colver-session/schema/`.
//!
//! Le vocabulaire couvre toutes les variantes P0 (TA/SA, générale, phases de la
//! belote classique) pour que leur arrivée ne change pas la version du schéma.
//! Ce que le profil `upstream_legacy` ne sait pas représenter est refusé par la
//! conversion [`legacy`], jamais deviné.
//!
//! Les indices internes du moteur (32 cartes, 43 actions d'enchères) ne font pas
//! partie du schéma : la seule table de conversion est le module [`legacy`].

mod error;
pub mod legacy;
mod rng;
mod session;
mod types;

pub use error::{ErrorCode, SessionError};
pub use session::{DealResult, Match, UPSTREAM_LEGACY};
pub use types::{Action, Card, Contract, ParseCardError, Phase, Rank, Seat, Suit, Team, Trump};

/// Version du schéma JSON partagé avec `belote-app`.
///
/// Tout changement incompatible l'incrémente et met à jour les exemples de
/// `schema/`. Ajouter une valeur à une énumération ou un nouveau type d'action
/// est compatible.
pub const SCHEMA_VERSION: u32 = 1;
