//! Événements typés produits par chaque opération acceptée.
//!
//! Un événement public peut être remis à tous ; un événement privé n'est remis
//! qu'à son siège destinataire. Aucun événement public ne contient une carte
//! non jouée, sauf celles d'une annonce retenue, montrées à la résolution.

use serde::{Deserialize, Serialize};

use crate::types::{Action, Announcement, Card, Nature, Seat, Team};
use crate::view::{ByTeam, ContractView, DealResult, RevealedAnnouncement, TrickView};

/// Événement de partie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// Nouvelle donne distribuée ; en belote classique, avec la retourne, publique (CLA-01).
    DealStarted {
        deal_number: u32,
        dealer: Seat,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turned_card: Option<Card>,
    },
    /// Main reçue — **privé**, remis au seul siège concerné. En belote classique, une
    /// seconde fois après la prise : la main complète de huit cartes.
    HandDealt { seat: Seat, cards: Vec<Card> },
    /// Parole ou carte jouée : public. Déclaration d'annonce : **privé**, remis à son seul
    /// auteur (les autres reçoivent `announcement_declared`).
    PlayerActed { seat: Seat, action: Action },
    /// Enchères closes sur un contrat.
    ContractSet { contract: ContractView },
    /// Ce que le siège pourra annoncer au premier pli, à la clôture des enchères — **privé**,
    /// profils à annonces seulement (ANN-03). Vide : rien à annoncer.
    AnnouncementProposed { seat: Seat, announcements: Vec<Announcement> },
    /// Déclaration d'un siège au premier pli : sa nature seule, `null` pour « pas d'annonce »
    /// (ARB-15).
    AnnouncementDeclared { seat: Seat, nature: Option<Nature> },
    /// Résolution, à la fin du premier pli : les seules annonces retenues, montrées en
    /// entier (ARB-03). Liste vide : aucune annonce retenue.
    AnnouncementsResolved { retained: Vec<RevealedAnnouncement> },
    /// Belote (première carte de la paire) ou rebelote (seconde).
    Belote { seat: Seat, rebelote: bool },
    /// Pli terminé ; `number` à partir de 1.
    TrickWon { number: u8, trick: TrickView },
    /// Donne terminée (ou annulée) et score du match après elle.
    DealEnded { result: DealResult, match_scores: ByTeam },
    /// Fin du match.
    MatchEnded { winner: Team, match_scores: ByTeam },
}

/// Destinataires d'un événement : `"public"` ou `{"seat":"south"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    Public,
    Seat(Seat),
}

impl Audience {
    /// L'événement peut-il être remis à ce siège ?
    pub fn includes(self, seat: Seat) -> bool {
        match self {
            Audience::Public => true,
            Audience::Seat(s) => s == seat,
        }
    }
}

/// Un événement et ses destinataires.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRecord {
    pub audience: Audience,
    pub event: Event,
}

impl EventRecord {
    pub(crate) fn public(event: Event) -> EventRecord {
        EventRecord {
            audience: Audience::Public,
            event,
        }
    }

    pub(crate) fn private(seat: Seat, event: Event) -> EventRecord {
        EventRecord {
            audience: Audience::Seat(seat),
            event,
        }
    }
}

/// Résultat d'une opération acceptée : nouvelle révision et événements produits, dans l'ordre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transition {
    pub revision: u64,
    pub events: Vec<EventRecord>,
}

impl Transition {
    /// Événements à remettre à un siège : publics, et privés qui lui sont destinés.
    pub fn events_for(&self, seat: Seat) -> Vec<Event> {
        self.events
            .iter()
            .filter(|r| r.audience.includes(seat))
            .map(|r| r.event.clone())
            .collect()
    }

    /// Événements publics seulement (spectateur, journal public).
    pub fn public_events(&self) -> Vec<Event> {
        self.events
            .iter()
            .filter(|r| r.audience == Audience::Public)
            .map(|r| r.event.clone())
            .collect()
    }
}
