//! Vue filtrée d'un siège : tout ce que ce joueur a le droit de voir, et rien d'autre.
//!
//! Une vue se construit uniquement à partir de la main du siège et de
//! l'information publique (enchères, cartes jouées, annonces de belote, scores).
//! Elle ne contient jamais la graine, l'état du générateur ni une carte non jouée
//! d'un autre siège.

use colver_core::announce::Declaration;
use colver_core::card::{card_count, CardIter, EMPTY};
use colver_core::state::{GameState, Phase as CorePhase, TRUMP_ALL};
use colver_core::trick::trick_winner;
use serde::{Deserialize, Serialize};

use crate::legacy;
use crate::types::{Action, Announcement, Card, Contract, Nature, Phase, Seat, Team};

/// Une valeur par équipe : `{"ns": …, "ew": …}`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ByTeam {
    pub ns: i32,
    pub ew: i32,
}

impl ByTeam {
    pub fn new(values: [i32; 2]) -> ByTeam {
        ByTeam {
            ns: values[0],
            ew: values[1],
        }
    }

    pub fn get(&self, team: Team) -> i32 {
        match team {
            Team::Ns => self.ns,
            Team::Ew => self.ew,
        }
    }
}

/// Une valeur par siège : `{"north": …, "east": …, "south": …, "west": …}`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BySeat {
    pub north: u8,
    pub east: u8,
    pub south: u8,
    pub west: u8,
}

/// Niveau de coinche d'un contrat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoincheLevel {
    None,
    Coinche,
    Surcoinche,
}

/// Contrat de la donne : `{"kind":"points","value":100,"trump":"hearts","bidder":"north","coinche":"none"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContractView {
    #[serde(flatten)]
    pub contract: Contract,
    pub bidder: Seat,
    pub coinche: CoincheLevel,
}

/// Une carte posée sur la table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayedCard {
    pub seat: Seat,
    pub card: Card,
}

/// Un pli : cartes dans l'ordre où elles ont été jouées, à partir du meneur.
/// `winner` n'est présent que pour un pli terminé.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrickView {
    pub leader: Seat,
    pub cards: Vec<PlayedCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<Seat>,
}

/// Une action et le siège qui l'a faite (parole dans `bids`, ou action du journal d'une donne).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeatAction {
    pub seat: Seat,
    pub action: Action,
}

/// Belote annoncée (publique dès la première carte de la paire) ;
/// `rebelote` quand la seconde carte est jouée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BeloteView {
    pub seat: Seat,
    pub rebelote: bool,
}

/// Annonce retenue, montrée à tous à la résolution.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RevealedAnnouncement {
    pub seat: Seat,
    pub announcement: Announcement,
    /// Les cartes de l'annonce.
    pub cards: Vec<Card>,
    /// Sa valeur sous l'atout du contrat.
    pub points: u16,
}

/// Déclaration d'un siège au premier pli, telle que le siège qui regarde a le droit de la
/// connaître.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AnnouncementView {
    pub seat: Seat,
    /// Nature déclarée ; `null` pour « pas d'annonce ».
    pub nature: Option<Nature>,
    /// L'annonce en entier : la sienne, ou une annonce retenue après la résolution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announcement: Option<Announcement>,
    /// Après la résolution, pour une annonce : retenue ou non. Absent avant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained: Option<bool>,
    /// Valeur d'une annonce retenue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<u16>,
}

/// Résultat d'une donne terminée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DealResult {
    /// Numéro de la donne dans le match, à partir de 1.
    pub number: u32,
    pub dealer: Seat,
    /// Quatre passes : la donne est annulée et marque 0-0.
    pub voided: bool,
    /// Points marqués par la donne.
    pub scores: ByTeam,
}

impl DealResult {
    pub fn score(&self, team: Team) -> i32 {
        self.scores.get(team)
    }
}

/// Vue complète d'un siège, envoyée à la connexion, à la reconnexion et après
/// chaque changement. Les événements en donnent le détail incrémental.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    pub schema_version: u32,
    pub ruleset: String,
    pub revision: u64,
    pub seat: Seat,
    pub phase: Phase,
    pub deal_number: u32,
    pub dealer: Seat,
    pub current_player: Option<Seat>,
    pub own_hand: Vec<Card>,
    pub hand_sizes: BySeat,
    /// Paroles de la donne en cours, dans l'ordre.
    pub bids: Vec<SeatAction>,
    pub contract: Option<ContractView>,
    /// Belote classique (CLA-01) : la retourne, publique, sur la table pendant la prise
    /// puis chez le preneur. Absente hors classique.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turned_card: Option<Card>,
    /// Pli en cours pendant le jeu (éventuellement vide, avec son meneur).
    pub current_trick: Option<TrickView>,
    /// Dernier pli terminé de la donne en cours.
    pub last_trick: Option<TrickView>,
    pub tricks_won: ByTeam,
    /// Points de cartes ramassés dans la donne (dix de der compris en fin de donne).
    pub trick_points: ByTeam,
    pub belotes: Vec<BeloteView>,
    /// Déclarations d'annonces de la donne, une par siège qui a déclaré, dans l'ordre des
    /// sièges (profils à annonces). Absent si vide.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub announcements: Vec<AnnouncementView>,
    pub match_scores: ByTeam,
    /// Donnes terminées du match, dans l'ordre.
    pub deals: Vec<DealResult>,
    pub winner: Option<Team>,
    /// Actions légales de ce siège ; vide si ce n'est pas son tour.
    pub legal_actions: Vec<Action>,
}

pub(crate) fn seat(index: u8) -> Seat {
    Seat::from_index(index % 4).unwrap_or(Seat::North)
}

pub(crate) fn cards(set: u32) -> Vec<Card> {
    CardIter(set).filter_map(Card::from_index).collect()
}

pub(crate) fn hand_sizes(state: &GameState) -> BySeat {
    let n = |s: usize| card_count(state.hands[s]) as u8;
    BySeat {
        north: n(0),
        east: n(1),
        south: n(2),
        west: n(3),
    }
}

/// Contrat de la donne, une fois les enchères closes.
pub(crate) fn contract_view(state: &GameState) -> Option<ContractView> {
    if state.phase == CorePhase::Bidding || state.contract.value == 0 {
        return None;
    }
    Some(ContractView {
        contract: legacy::contract_from_engine(&state.contract)?,
        bidder: seat(state.last_bidder),
        coinche: match state.contract.coinche {
            0 => CoincheLevel::None,
            1 => CoincheLevel::Coinche,
            _ => CoincheLevel::Surcoinche,
        },
    })
}

fn trick_cards(trick: &[u8; 4], leader: u8) -> Vec<PlayedCard> {
    (0..4)
        .map(|i| (leader + i) % 4)
        .filter(|&s| trick[s as usize] != EMPTY)
        .filter_map(|s| {
            Some(PlayedCard {
                seat: seat(s),
                card: Card::from_index(trick[s as usize])?,
            })
        })
        .collect()
}

/// Retourne de la belote classique, publique ; `None` hors classique.
pub(crate) fn turned_card(state: &GameState) -> Option<Card> {
    Card::from_index(state.turned_card()?)
}

/// Pli en cours, pendant la phase de jeu.
pub(crate) fn current_trick(state: &GameState) -> Option<TrickView> {
    if state.phase != CorePhase::Playing {
        return None;
    }
    Some(TrickView {
        leader: seat(state.trick_lead),
        cards: trick_cards(&state.current_trick, state.trick_lead),
        winner: None,
    })
}

/// Plis terminés de la donne, avec meneur et gagnant : le premier meneur et les
/// gagnants sont ceux du moteur (en générale, le déclarant entame).
pub(crate) fn completed_tricks(state: &GameState) -> Vec<TrickView> {
    if state.contract.value == 0 {
        return Vec::new();
    }
    let n = (state.tricks_won[0] + state.tricks_won[1]).min(8) as usize;
    let mut leader = state.first_trick_leader();
    let mut tricks = Vec::with_capacity(n);
    for (i, cards) in state.trick_history.iter().take(n).enumerate() {
        let winner = state.trick_winner_at(i).unwrap_or_else(|| trick_winner(cards, leader, &state.contract));
        tricks.push(TrickView {
            leader: seat(leader),
            cards: trick_cards(cards, leader),
            winner: Some(seat(winner)),
        });
        leader = winner;
    }
    tricks
}

/// Belotes annoncées, par couleur : au plus une à l'atout couleur, jusqu'à quatre en
/// TA (TRU-03), aucune en SA.
pub(crate) fn belotes(state: &GameState) -> Vec<BeloteView> {
    if state.contract.trump == TRUMP_ALL {
        return (0..4)
            .map(|suit| state.belote_in_suit(suit))
            .filter(|&(status, _)| status >= 1)
            .map(|(status, holder)| BeloteView {
                seat: seat(holder),
                rebelote: status >= 2,
            })
            .collect();
    }
    (0..2)
        .filter(|&t| state.belote[t] >= 1)
        .map(|t| BeloteView {
            seat: seat(state.belote_player[t]),
            rebelote: state.belote[t] >= 2,
        })
        .collect()
}

/// Annonces retenues, une fois résolues, montrées en entier.
pub(crate) fn revealed_announcements(state: &GameState) -> Vec<RevealedAnnouncement> {
    if !state.announcements_resolved() {
        return Vec::new();
    }
    (0..4u8)
        .filter_map(|s| match state.declaration(s) {
            Declaration::Known(c) => Some(RevealedAnnouncement {
                seat: seat(s),
                announcement: legacy::announcement_from_engine(c)?,
                cards: cards(c.cards()),
                points: c.points(state.contract.trump),
            }),
            _ => None,
        })
        .collect()
}

/// Déclarations vues par `viewer`. Des autres sièges, la nature seule jusqu'à la
/// résolution ; après, les annonces retenues en entier. La sienne en entier, prise dans ses
/// propres actions (`own`) : après la résolution, l'état ne garde d'une annonce perdue que
/// sa nature.
pub(crate) fn announcements(state: &GameState, viewer: Seat, own: Option<Announcement>) -> Vec<AnnouncementView> {
    let resolved = state.announcements_resolved();
    let trump = state.contract.trump;
    (0..4u8)
        .filter_map(|s| {
            let who = seat(s);
            let mine = who == viewer;
            let view = |nature, announcement, retained, points| AnnouncementView {
                seat: who,
                nature,
                announcement,
                retained,
                points,
            };
            match state.declaration(s) {
                Declaration::Pending => None,
                Declaration::Nothing => Some(view(None, None, None, None)),
                Declaration::Known(c) => {
                    let nature = Some(legacy::nature_from_engine(c.nature()));
                    if resolved {
                        let a = legacy::announcement_from_engine(c);
                        Some(view(nature, a, Some(true), Some(c.points(trump))))
                    } else {
                        Some(view(nature, if mine { own } else { None }, None, None))
                    }
                }
                Declaration::Nature(n) => {
                    let nature = Some(legacy::nature_from_engine(n));
                    Some(view(nature, if mine { own } else { None }, resolved.then_some(false), None))
                }
            }
        })
        .collect()
}
