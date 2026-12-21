//! Match validé : la seule façon de faire avancer une partie.
//!
//! Chaque opération vérifie, dans cet ordre, la fin de match, la révision, la
//! phase, le siège et la légalité, **avant** toute mutation. Une opération refusée
//! ne change ni l'état, ni le générateur, ni l'historique, ni la révision.
//! Aucune entrée ne peut faire paniquer l'API.

use colver_core::bidding::NUM_BID_ACTIONS;
use colver_core::card::{card_to_bit, CardIter, NUM_CARDS};
use colver_core::match_end::match_winner;
use colver_core::state::{GameState, Phase as CorePhase};

use crate::error::{ErrorCode, SessionError};
use crate::legacy::LegacyAction;
use crate::rng::SplitMix64;
use crate::types::{Action, Card, Phase, Seat, Team};

/// Identifiant du seul profil accepté pour l'instant. Les profils maison
/// (`house_coinche`, …) arrivent avec RUL-01 et les lots suivants.
pub const UPSTREAM_LEGACY: &str = "upstream_legacy";

/// Résultat d'une donne terminée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DealResult {
    /// Numéro de la donne dans le match, à partir de 1.
    pub number: u32,
    pub dealer: Seat,
    /// Quatre passes : la donne est annulée et marque 0-0.
    pub voided: bool,
    /// Points marqués par la donne, indexés par [`Team::index`].
    pub scores: [i32; 2],
}

impl DealResult {
    pub fn score(&self, team: Team) -> i32 {
        self.scores[team.index() as usize]
    }
}

/// Étape du match, au-dessus de l'état de donne du moteur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Une donne est en cours (enchères ou jeu).
    InDeal,
    /// La donne est finie ; l'hôte appelle [`Match::start_next_deal`].
    DealOver,
    /// Une équipe a gagné ; plus aucune opération n'est acceptée.
    MatchOver(Team),
}

/// Une partie complète sous le profil `upstream_legacy`.
///
/// Opérations de confiance : [`Match::create`], [`Match::start_next_deal`] et les
/// accesseurs qui lisent l'état complet (comme [`Match::hand`]) sont réservés à
/// l'hôte. Ce qu'un joueur a le droit de voir passera par les vues filtrées (SES-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    rng: SplitMix64,
    state: GameState,
    stage: Stage,
    revision: u64,
    scores: [i32; 2],
    deal_number: u32,
    results: Vec<DealResult>,
}

impl Match {
    /// Crée un match et distribue la première donne. Le premier donneur et toutes
    /// les mains découlent de `seed`, que l'hôte tire d'une source sûre et garde secrète.
    pub fn create(ruleset: &str, seed: u64) -> Result<Match, SessionError> {
        if ruleset != UPSTREAM_LEGACY {
            return Err(ErrorCode::UnsupportedRuleset.into());
        }
        let mut rng = SplitMix64::new(seed);
        let dealer = rng.below(4) as u8;
        let state = deal(&mut rng, dealer);
        Ok(Match {
            rng,
            state,
            stage: Stage::InDeal,
            revision: 0,
            scores: [0, 0],
            deal_number: 1,
            results: Vec::new(),
        })
    }

    /// Révision courante. Elle augmente de 1 à chaque opération acceptée.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn phase(&self) -> Phase {
        match self.stage {
            Stage::MatchOver(_) => Phase::MatchOver,
            Stage::DealOver => Phase::DealOver,
            Stage::InDeal => match self.state.phase {
                CorePhase::Bidding => Phase::Bidding,
                CorePhase::Playing => Phase::Play,
                // Une donne terminée fait toujours passer en DealOver ou MatchOver.
                CorePhase::Done => Phase::DealOver,
            },
        }
    }

    /// Joueur attendu, ou `None` entre deux donnes et après la fin du match.
    pub fn current_player(&self) -> Option<Seat> {
        match self.stage {
            Stage::InDeal => Seat::from_index(self.state.current_player()),
            _ => None,
        }
    }

    /// Donneur de la donne en cours (ou de la dernière donne jouée).
    pub fn dealer(&self) -> Seat {
        seat(self.state.dealer)
    }

    /// Numéro de la donne en cours (ou de la dernière donne jouée), à partir de 1.
    pub fn deal_number(&self) -> u32 {
        self.deal_number
    }

    /// Score cumulé d'une équipe.
    pub fn score(&self, team: Team) -> i32 {
        self.scores[team.index() as usize]
    }

    /// Résultats des donnes terminées, dans l'ordre.
    pub fn deal_results(&self) -> &[DealResult] {
        &self.results
    }

    /// Équipe gagnante, une fois le match terminé.
    pub fn winner(&self) -> Option<Team> {
        match self.stage {
            Stage::MatchOver(team) => Some(team),
            _ => None,
        }
    }

    /// Main d'un siège, dans l'ordre des indices du moteur. Opération de confiance :
    /// ne jamais l'envoyer à un autre joueur.
    pub fn hand(&self, seat: Seat) -> Vec<Card> {
        CardIter(self.state.hands[seat.index() as usize])
            .filter_map(Card::from_index)
            .collect()
    }

    /// Actions légales du siège : vide si ce n'est pas son tour.
    pub fn legal_actions(&self, seat: Seat) -> Vec<Action> {
        if self.current_player() != Some(seat) {
            return Vec::new();
        }
        let mask = self.state.legal_actions();
        let (limit, as_action): (usize, fn(u8) -> LegacyAction) = match self.state.phase {
            CorePhase::Bidding => (NUM_BID_ACTIONS, LegacyAction::Bid),
            CorePhase::Playing => (NUM_CARDS, LegacyAction::Card),
            CorePhase::Done => return Vec::new(),
        };
        (0..limit as u8)
            .filter(|&i| mask & (1u64 << i) != 0)
            .filter_map(|i| Action::from_legacy(as_action(i)))
            .collect()
    }

    /// Applique l'action d'un joueur et renvoie la nouvelle révision.
    ///
    /// Erreurs, dans l'ordre de vérification : `MATCH_OVER`, `STALE_REVISION`,
    /// `WRONG_PHASE` (entre deux donnes, ou action d'une autre phase), `NOT_YOUR_TURN`,
    /// `INVALID_ACTION` (illégale, carte absente de la main, ou non représentable
    /// par le profil). En cas d'erreur, rien ne change.
    pub fn apply_action(
        &mut self,
        seat: Seat,
        action: Action,
        expected_revision: u64,
    ) -> Result<u64, SessionError> {
        self.check_open(expected_revision)?;
        if self.stage != Stage::InDeal {
            return Err(ErrorCode::WrongPhase.into());
        }
        let in_bidding = self.state.phase == CorePhase::Bidding;
        let is_bid_action = !matches!(action, Action::PlayCard { .. });
        if in_bidding != is_bid_action {
            return Err(ErrorCode::WrongPhase.into());
        }
        if self.current_player() != Some(seat) {
            return Err(ErrorCode::NotYourTurn.into());
        }
        let index = match action.to_legacy() {
            Some(LegacyAction::Bid(i)) | Some(LegacyAction::Card(i)) => i,
            None => return Err(ErrorCode::InvalidAction.into()),
        };
        if self.state.legal_actions() & (1u64 << index) == 0 {
            return Err(ErrorCode::InvalidAction.into());
        }

        // Validé : seule partie qui modifie l'état.
        self.state.step(index);
        if self.state.is_terminal() {
            self.finish_deal();
        }
        self.revision += 1;
        Ok(self.revision)
    }

    /// Distribue la donne suivante, donneur suivant (y compris après une donne
    /// annulée). Opération de l'hôte, acceptée seulement entre deux donnes.
    pub fn start_next_deal(&mut self, expected_revision: u64) -> Result<u64, SessionError> {
        self.check_open(expected_revision)?;
        if self.stage != Stage::DealOver {
            return Err(ErrorCode::WrongPhase.into());
        }
        let dealer = (self.state.dealer + 1) % 4;
        self.state = deal(&mut self.rng, dealer);
        self.stage = Stage::InDeal;
        self.deal_number += 1;
        self.revision += 1;
        Ok(self.revision)
    }

    fn check_open(&self, expected_revision: u64) -> Result<(), SessionError> {
        if let Stage::MatchOver(_) = self.stage {
            return Err(ErrorCode::MatchOver.into());
        }
        if expected_revision != self.revision {
            return Err(ErrorCode::StaleRevision.into());
        }
        Ok(())
    }

    fn finish_deal(&mut self) {
        // Donne passée : aucun contrat (même test que `game_loop::was_passed_out`).
        let voided = self.state.contract.value == 0;
        let scores = if voided {
            [0, 0]
        } else {
            let s = self.state.deal_score().scores;
            [i32::from(s[0]), i32::from(s[1])]
        };
        self.scores[0] += scores[0];
        self.scores[1] += scores[1];
        self.results.push(DealResult {
            number: self.deal_number,
            dealer: seat(self.state.dealer),
            voided,
            scores,
        });
        self.stage = match match_winner(self.scores).and_then(Team::from_index) {
            Some(team) => Stage::MatchOver(team),
            None => Stage::DealOver,
        };
    }
}

/// Mélange les 32 cartes et en donne 8 à chaque siège.
fn deal(rng: &mut SplitMix64, dealer: u8) -> GameState {
    let mut cards: [u8; NUM_CARDS] = core::array::from_fn(|i| i as u8);
    rng.shuffle(&mut cards);
    let mut hands = [0u32; 4];
    for (i, &card) in cards.iter().enumerate() {
        hands[i / 8] |= card_to_bit(card);
    }
    GameState::new(dealer, hands)
}

fn seat(index: u8) -> Seat {
    Seat::from_index(index % 4).unwrap_or(Seat::North)
}
