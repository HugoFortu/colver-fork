//! Snapshot de confiance, restauration et rejeu du journal.
//!
//! Le snapshot ne recopie pas la mémoire du moteur : il garde les mains au début
//! de la donne en cours et les actions jouées depuis, et la restauration les
//! rejoue par le chemin validé de [`Match::apply_action`]. Il ne dépend donc pas de
//! la disposition interne de `GameState`, et un snapshot incohérent est refusé au
//! lieu de produire un état impossible.
//!
//! **Opération de confiance.** Un snapshot contient toutes les mains et l'état du
//! générateur, qui détermine les donnes suivantes : il reste côté serveur (ou
//! dans le stockage privé de l'application hors connexion) et n'est jamais envoyé
//! à un client.

use colver_core::card::{card_to_bit, ALL_CARDS};
use colver_core::match_end::match_over;
use colver_core::ruleset::{Options, Profile, Ruleset};
use colver_core::state::GameState;
use serde::{Deserialize, Serialize};

use crate::error::{ErrorCode, SessionError};
use crate::event::Transition;
use crate::rng::SplitMix64;
use crate::session::{Match, Stage};
use crate::types::{Action, Card, Seat};
use crate::view::{self, DealResult, SeatAction};

/// Version du format de snapshot. Un snapshot d'une autre version est refusé
/// (`SNAPSHOT_INCOMPATIBLE`) ; toute évolution du format l'incrémente.
///
/// v2 (RUL-01) : `ruleset` devient la configuration complète du match et
/// `ruleset_fingerprint` est ajouté. Aucun snapshot v1 n'a été persisté hors des
/// tests, d'où un refus plutôt qu'une migration.
pub const SNAPSHOT_VERSION: u32 = 2;

/// Moteur qui a produit le snapshot, pour le diagnostic.
pub const ENGINE: &str = concat!("colver-session ", env!("CARGO_PKG_VERSION"));

/// Mains des quatre sièges.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatHands {
    pub north: Vec<Card>,
    pub east: Vec<Card>,
    pub south: Vec<Card>,
    pub west: Vec<Card>,
}

impl SeatHands {
    fn get(&self, seat: Seat) -> &[Card] {
        match seat {
            Seat::North => &self.north,
            Seat::East => &self.east,
            Seat::South => &self.south,
            Seat::West => &self.west,
        }
    }
}

/// Configuration des règles d'un match : profil et options (`house-rules.md` §1.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesetConfig {
    pub profile: String,
    pub target: u16,
    pub announcements: bool,
    pub all_trump_no_trump: bool,
    pub generale: bool,
}

impl RulesetConfig {
    pub fn of(ruleset: &Ruleset) -> RulesetConfig {
        let o = ruleset.options();
        RulesetConfig {
            profile: ruleset.profile().name().to_string(),
            target: o.target,
            announcements: o.announcements,
            all_trump_no_trump: o.all_trump_no_trump,
            generale: o.generale,
        }
    }

    /// Règles décrites, si le moteur les accepte.
    pub fn ruleset(&self) -> Result<Ruleset, SessionError> {
        let unsupported = || SessionError::new(ErrorCode::UnsupportedRuleset);
        let profile = Profile::from_name(&self.profile).ok_or_else(unsupported)?;
        let options = Options {
            announcements: self.announcements,
            all_trump_no_trump: self.all_trump_no_trump,
            generale: self.generale,
            target: self.target,
        };
        Ruleset::new(profile, options).map_err(|_| unsupported())
    }
}

/// État complet d'un match, sérialisable, pour reprendre après un redémarrage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedSnapshot {
    pub snapshot_version: u32,
    /// Informatif : la compatibilité se juge sur `snapshot_version`.
    pub engine: String,
    pub ruleset: RulesetConfig,
    /// Empreinte des règles au moment du snapshot (`Ruleset::fingerprint`). Si les
    /// règles du profil ont changé depuis, la restauration est refusée.
    pub ruleset_fingerprint: String,
    pub revision: u64,
    /// État du générateur, en chaîne décimale (un `u64` ne tient pas dans un
    /// nombre JSON lu en double précision).
    #[serde(with = "u64_as_string")]
    pub rng_state: u64,
    pub deal_number: u32,
    pub dealer: Seat,
    /// Mains au début de la donne en cours.
    pub hands: SeatHands,
    /// Actions acceptées de la donne en cours, dans l'ordre.
    pub actions: Vec<SeatAction>,
    /// Donnes terminées avant la donne en cours.
    pub previous_deals: Vec<DealResult>,
}

/// Opération du journal d'une partie : `{"op":"action","seat":…,"action":…}` ou
/// `{"op":"start_next_deal"}`. Rejouer le journal depuis la graine redonne
/// exactement le même match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    Action { seat: Seat, action: Action },
    StartNextDeal,
}

impl Match {
    /// Applique une opération du journal.
    pub fn apply(&mut self, op: Operation, expected_revision: u64) -> Result<Transition, SessionError> {
        match op {
            Operation::Action { seat, action } => self.apply_action(seat, action, expected_revision),
            Operation::StartNextDeal => self.start_next_deal(expected_revision),
        }
    }

    /// Rejoue un journal depuis la création. Échoue à la première opération refusée.
    pub fn replay(ruleset: &str, seed: u64, journal: &[Operation]) -> Result<Match, SessionError> {
        let (mut m, _) = Match::create(ruleset, seed)?;
        for op in journal {
            let revision = m.revision;
            m.apply(*op, revision)?;
        }
        Ok(m)
    }

    /// Snapshot de confiance de l'état courant.
    pub fn snapshot(&self) -> TrustedSnapshot {
        let finished_in_deal = usize::from(self.stage != Stage::InDeal);
        let previous = self.results.len() - finished_in_deal;
        let hands = |s: usize| view::cards(self.deal_hands[s]);
        TrustedSnapshot {
            snapshot_version: SNAPSHOT_VERSION,
            engine: ENGINE.to_string(),
            ruleset: RulesetConfig::of(&self.ruleset),
            ruleset_fingerprint: self.ruleset.fingerprint(),
            revision: self.revision,
            rng_state: self.rng.state(),
            deal_number: self.deal_number,
            dealer: self.dealer(),
            hands: SeatHands {
                north: hands(0),
                east: hands(1),
                south: hands(2),
                west: hands(3),
            },
            actions: self.deal_actions.clone(),
            previous_deals: self.results[..previous].to_vec(),
        }
    }

    /// Restaure un match depuis un snapshot. Refuse un autre format ou des règles
    /// qui ont changé depuis (`SNAPSHOT_INCOMPATIBLE`), un profil que le moteur ne
    /// joue pas (`UNSUPPORTED_RULESET`) et tout snapshot incohérent
    /// (`INVALID_SNAPSHOT`), sans jamais paniquer.
    pub fn restore(snapshot: &TrustedSnapshot) -> Result<Match, SessionError> {
        if snapshot.snapshot_version != SNAPSHOT_VERSION {
            return Err(ErrorCode::SnapshotIncompatible.into());
        }
        let ruleset = snapshot.ruleset.ruleset()?;
        if snapshot.ruleset_fingerprint != ruleset.fingerprint() {
            return Err(ErrorCode::SnapshotIncompatible.into());
        }
        let invalid = || SessionError::new(ErrorCode::InvalidSnapshot);

        // Mains de départ : 8 cartes par siège et les 32 cartes présentes, donc
        // chacune une seule fois.
        let mut hands = [0u32; 4];
        for seat in Seat::ALL {
            let cards = snapshot.hands.get(seat);
            if cards.len() != 8 {
                return Err(invalid());
            }
            for card in cards {
                hands[seat.index() as usize] |= card_to_bit(card.index());
            }
        }
        if hands.iter().fold(0, |a, h| a | h) != ALL_CARDS {
            return Err(invalid());
        }

        // Donnes précédentes : numérotées, donneur tournant, match pas encore fini.
        let previous = &snapshot.previous_deals;
        if snapshot.deal_number as usize != previous.len() + 1 {
            return Err(invalid());
        }
        let mut scores = [0i32; 2];
        for (k, deal) in previous.iter().enumerate() {
            let next_dealer = previous.get(k + 1).map_or(snapshot.dealer, |d| d.dealer);
            let voided_ok = !deal.voided || (deal.scores.ns == 0 && deal.scores.ew == 0);
            if deal.number as usize != k + 1 || next_dealer != deal.dealer.next() || !voided_ok {
                return Err(invalid());
            }
            scores[0] = scores[0].checked_add(deal.scores.ns).ok_or_else(invalid)?;
            scores[1] = scores[1].checked_add(deal.scores.ew).ok_or_else(invalid)?;
        }
        if match_over(ruleset.match_end(), scores) {
            return Err(invalid());
        }

        // Révision : au moins une par action de la donne et par donne commencée.
        let replayed = snapshot.actions.len() as u64;
        let minimum = replayed + previous.len() as u64;
        if snapshot.revision < minimum {
            return Err(invalid());
        }

        let mut state = GameState::new(snapshot.dealer.index(), hands);
        state.ruleset = ruleset.id();
        let mut m = Match {
            rng: SplitMix64::new(snapshot.rng_state),
            state,
            stage: Stage::InDeal,
            revision: snapshot.revision - replayed,
            scores,
            deal_number: snapshot.deal_number,
            results: previous.clone(),
            deal_hands: hands,
            deal_actions: Vec::with_capacity(snapshot.actions.len()),
            ruleset,
        };
        // Rejeu validé de la donne en cours : la moindre action illégale invalide le snapshot.
        for a in &snapshot.actions {
            let revision = m.revision;
            m.apply_action(a.seat, a.action, revision).map_err(|_| invalid())?;
        }
        Ok(m)
    }
}

mod u64_as_string {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&value.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}
