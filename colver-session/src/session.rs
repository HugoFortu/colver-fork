//! Match validé : la seule façon de faire avancer une partie.
//!
//! Chaque opération vérifie, dans cet ordre, la fin de match, la révision, la
//! phase, le siège et la légalité, **avant** toute mutation. Une opération refusée
//! ne change ni l'état, ni le générateur, ni l'historique, ni la révision.
//! Aucune entrée ne peut faire paniquer l'API.

use colver_core::announce::{self, combinations, declarable, ANNOUNCE, NO_ANNOUNCEMENT};
use colver_core::bid_schema::{apply_bid, legal_bid_mask};
use colver_core::card::{card_to_bit, NUM_CARDS};
use colver_core::classic::{self, CHOOSE_TRUMP, TAKE, TAKE_PASS};
use colver_core::ruleset::DealPolicy;
use colver_core::{match_end, scoring};
use colver_core::ruleset::Ruleset;
use colver_core::state::{GameState, Phase as CorePhase, TRUMP_ALL};

use crate::error::{ErrorCode, SessionError};
use crate::event::{Event, EventRecord, Transition};
use crate::legacy::LegacyAction;
use crate::rng::SplitMix64;
use crate::types::{Action, Announcement, Card, Phase, Seat, Team};
use crate::view::{self, SeatAction, ByTeam, DealResult, PlayerView};
use crate::SCHEMA_VERSION;

/// Identifiant du seul profil accepté pour l'instant. Les profils maison
/// (`house_coinche`, …) arrivent avec RUL-01 et les lots suivants.
pub const UPSTREAM_LEGACY: &str = "upstream_legacy";

/// Étape du match, au-dessus de l'état de donne du moteur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Une donne est en cours (enchères ou jeu).
    InDeal,
    /// La donne est finie ; l'hôte appelle [`Match::start_next_deal`].
    DealOver,
    /// Une équipe a gagné ; plus aucune opération n'est acceptée.
    MatchOver(Team),
}

/// Une partie complète sous le profil `upstream_legacy`.
///
/// Opérations de confiance : [`Match::create`], [`Match::start_next_deal`] et
/// [`Match::hand`] sont réservées à l'hôte. Un joueur ne reçoit que
/// [`Match::observe`] pour son siège et les événements qui lui sont destinés
/// ([`Transition::events_for`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub(crate) rng: SplitMix64,
    pub(crate) state: GameState,
    pub(crate) stage: Stage,
    pub(crate) revision: u64,
    pub(crate) scores: [i32; 2],
    pub(crate) deal_number: u32,
    pub(crate) results: Vec<DealResult>,
    /// Mains au début de la donne en cours (pour le snapshot).
    pub(crate) deal_hands: [u32; 4],
    /// Retourne et ordre du talon au début de la donne en cours, en belote classique
    /// (`GameState::turn_up`, CLA-01) ; 0 ailleurs. Secret : snapshot de confiance seulement.
    pub(crate) deal_turn_up: u32,
    /// Actions acceptées de la donne en cours, dans l'ordre : paroles publiques
    /// (le moteur ne garde que la dernière enchère) et journal du snapshot.
    pub(crate) deal_actions: Vec<SeatAction>,
    /// Règles du match (RUL-01), fixes jusqu'à sa fin.
    pub(crate) ruleset: Ruleset,
}

impl Match {
    /// Crée un match et distribue la première donne. Le premier donneur et toutes
    /// les mains découlent de `seed`, que l'hôte tire d'une source sûre et garde secrète.
    ///
    /// La transition renvoyée (révision 0) annonce la donne et remet à chaque siège sa main.
    pub fn create(ruleset: &str, seed: u64) -> Result<(Match, Transition), SessionError> {
        let ruleset = Ruleset::from_name(ruleset).map_err(|_| SessionError::new(ErrorCode::UnsupportedRuleset))?;
        Ok(Match::start(ruleset, seed))
    }

    /// Match sous des règles déjà validées. `create` n'accepte que les profils ouverts ;
    /// les tests de la crate s'en servent pour des profils encore fermés
    /// (`Ruleset::for_evaluation`).
    pub(crate) fn start(ruleset: Ruleset, seed: u64) -> (Match, Transition) {
        let mut rng = SplitMix64::new(seed);
        let dealer = rng.below(4) as u8;
        let state = deal(&mut rng, dealer, &ruleset);
        let m = Match {
            rng,
            state,
            stage: Stage::InDeal,
            revision: 0,
            scores: [0, 0],
            deal_number: 1,
            results: Vec::new(),
            deal_hands: state.hands,
            deal_turn_up: state.turn_up,
            deal_actions: Vec::new(),
            ruleset,
        };
        let transition = Transition {
            revision: 0,
            events: m.deal_events(),
        };
        (m, transition)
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
                CorePhase::Taking if self.state.second_taking_round() => Phase::TakeRound2,
                CorePhase::Taking => Phase::TakeRound1,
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
        view::seat(self.state.dealer)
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
    /// ne jamais l'envoyer à un autre joueur (utiliser [`Match::observe`]).
    pub fn hand(&self, seat: Seat) -> Vec<Card> {
        view::cards(self.state.hands[seat.index() as usize])
    }

    /// Actions légales du siège : vide si ce n'est pas son tour.
    pub fn legal_actions(&self, seat: Seat) -> Vec<Action> {
        if self.current_player() != Some(seat) {
            return Vec::new();
        }
        match self.state.phase {
            // Masque élargi (schéma v2, ACT-01) : profil et moteur compris.
            CorePhase::Bidding => legal_bid_mask(&self.state).indices().filter_map(Action::from_bid_index_v2).collect(),
            // Prise de la classique (CLA-01) : passe, prise, ou choix d'une autre couleur.
            CorePhase::Taking => {
                let mask = classic::legal_takes(&self.state);
                (0..classic::NUM_TAKE_ACTIONS as u8).filter(|&a| mask & 1 << a != 0).filter_map(take_action).collect()
            }
            // Premier pli, avant sa carte, sous un profil à annonces : la déclaration (ANN-03).
            CorePhase::Playing if self.state.awaiting_declaration() => declarations(&self.state, seat),
            CorePhase::Playing => {
                let mask = self.state.legal_actions();
                (0..NUM_CARDS as u8)
                    .filter(|&i| mask & (1u64 << i) != 0)
                    .filter_map(|i| Action::from_legacy(LegacyAction::Card(i)))
                    .collect()
            }
            CorePhase::Done => Vec::new(),
        }
    }

    /// Vue filtrée du siège : sa main et l'information publique, rien d'autre.
    pub fn observe(&self, seat: Seat) -> PlayerView {
        let state = &self.state;
        PlayerView {
            schema_version: SCHEMA_VERSION,
            ruleset: self.ruleset.profile().name().to_string(),
            revision: self.revision,
            seat,
            phase: self.phase(),
            deal_number: self.deal_number,
            dealer: self.dealer(),
            current_player: self.current_player(),
            own_hand: self.hand(seat),
            hand_sizes: view::hand_sizes(state),
            bids: self.deal_actions.iter().copied().filter(|a| a.action.is_bid()).collect(),
            contract: view::contract_view(state),
            turned_card: view::turned_card(state),
            current_trick: view::current_trick(state),
            last_trick: view::completed_tricks(state).pop(),
            tricks_won: ByTeam::new([i32::from(state.tricks_won[0]), i32::from(state.tricks_won[1])]),
            trick_points: ByTeam::new([i32::from(state.points[0]), i32::from(state.points[1])]),
            belotes: view::belotes(state),
            announcements: view::announcements(state, seat, self.own_announcement(seat)),
            match_scores: ByTeam::new(self.scores),
            deals: self.results.clone(),
            winner: self.winner(),
            legal_actions: self.legal_actions(seat),
        }
    }

    /// Applique l'action d'un joueur.
    ///
    /// Erreurs, dans l'ordre de vérification : `MATCH_OVER`, `STALE_REVISION`,
    /// `WRONG_PHASE` (entre deux donnes, ou action d'une autre phase), `NOT_YOUR_TURN`,
    /// `INVALID_ACTION` (illégale, carte absente de la main, carte avant sa déclaration
    /// d'annonce, déclaration hors de son moment, ou non représentable par le profil). En
    /// cas d'erreur, rien ne change.
    pub fn apply_action(
        &mut self,
        seat: Seat,
        action: Action,
        expected_revision: u64,
    ) -> Result<Transition, SessionError> {
        self.check_open(expected_revision)?;
        if self.stage != Stage::InDeal {
            return Err(ErrorCode::WrongPhase.into());
        }
        let taking = self.state.phase == CorePhase::Taking;
        let in_bidding = self.state.phase == CorePhase::Bidding || taking;
        if in_bidding != action.is_bid() {
            return Err(ErrorCode::WrongPhase.into());
        }
        if self.current_player() != Some(seat) {
            return Err(ErrorCode::NotYourTurn.into());
        }
        // Une enchère se valide sur le masque v2 : une forme que le profil ne permet pas
        // (TA/SA ou générale sans l'option) est refusée ici. Une carte, sur le masque de
        // jeu du moteur.
        let index = if taking {
            match take_index(action) {
                Some(i) if classic::legal_takes(&self.state) & 1 << i != 0 => i,
                _ => return Err(ErrorCode::InvalidAction.into()),
            }
        } else if in_bidding {
            match action.to_bid_index_v2() {
                Some(i) if legal_bid_mask(&self.state).contains(i) => i,
                _ => return Err(ErrorCode::InvalidAction.into()),
            }
        } else if self.state.awaiting_declaration() {
            // Avant sa première carte : sa déclaration d'annonce, et rien d'autre.
            match declaration_index(&self.state, action) {
                Some(i) if announce::declaration_mask(&self.state) & 1 << (i - NO_ANNOUNCEMENT) != 0 => i,
                _ => return Err(ErrorCode::InvalidAction.into()),
            }
        } else {
            match action.to_legacy() {
                Some(LegacyAction::Card(i)) if self.state.legal_actions() & (1u64 << i) != 0 => i,
                _ => return Err(ErrorCode::InvalidAction.into()),
            }
        };

        // Validé : seule partie qui modifie l'état.
        let before = self.state;
        let declaring = action.is_declaration();
        if taking {
            classic::apply_take(&mut self.state, index).expect("prise validée sur le masque");
        } else if in_bidding {
            apply_bid(&mut self.state, index).expect("enchère validée sur le masque v2");
        } else if declaring {
            announce::apply_declaration(&mut self.state, index).expect("déclaration validée sur le masque");
        } else {
            self.state.step(index);
        }
        // Une déclaration n'est connue en entier que de son auteur ; les autres n'en
        // apprennent que la nature (ARB-15).
        let mut events = if declaring {
            let nature = match action {
                Action::Announce { announcement } => {
                    Some(crate::legacy::nature_from_engine(crate::legacy::announcement_to_engine(announcement).nature()))
                }
                _ => None,
            };
            vec![
                EventRecord::private(seat, Event::PlayerActed { seat, action }),
                EventRecord::public(Event::AnnouncementDeclared { seat, nature }),
            ]
        } else {
            vec![EventRecord::public(Event::PlayerActed { seat, action })]
        };
        self.deal_actions.push(SeatAction { seat, action });
        if in_bidding {
            if self.state.phase == CorePhase::Playing {
                if let Some(contract) = view::contract_view(&self.state) {
                    events.push(EventRecord::public(Event::ContractSet { contract }));
                }
                if taking {
                    // Donne complémentaire de la classique : chaque siège reçoit, en privé,
                    // sa main complète de huit cartes.
                    self.hand_events(&mut events);
                }
                self.proposal_events(&mut events);
            }
        } else if !declaring {
            self.play_events(&before, seat, &mut events);
        }
        if self.state.is_terminal() {
            self.finish_deal(&mut events);
        }
        self.revision += 1;
        Ok(Transition {
            revision: self.revision,
            events,
        })
    }

    /// Distribue la donne suivante, donneur suivant (y compris après une donne
    /// annulée). Opération de l'hôte, acceptée seulement entre deux donnes.
    pub fn start_next_deal(&mut self, expected_revision: u64) -> Result<Transition, SessionError> {
        self.check_open(expected_revision)?;
        if self.stage != Stage::DealOver {
            return Err(ErrorCode::WrongPhase.into());
        }
        let dealer = (self.state.dealer + 1) % 4;
        self.state = deal(&mut self.rng, dealer, &self.ruleset);
        self.stage = Stage::InDeal;
        self.deal_number += 1;
        self.deal_hands = self.state.hands;
        self.deal_turn_up = self.state.turn_up;
        self.deal_actions.clear();
        self.revision += 1;
        Ok(Transition {
            revision: self.revision,
            events: self.deal_events(),
        })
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

    /// Événements d'une donne qui commence : annonce publique (avec la retourne en
    /// classique), main privée par siège.
    fn deal_events(&self) -> Vec<EventRecord> {
        let mut events = vec![EventRecord::public(Event::DealStarted {
            deal_number: self.deal_number,
            dealer: self.dealer(),
            turned_card: view::turned_card(&self.state),
        })];
        self.hand_events(&mut events);
        events
    }

    /// Main de chaque siège, en privé.
    fn hand_events(&self, events: &mut Vec<EventRecord>) {
        for seat in Seat::ALL {
            events.push(EventRecord::private(
                seat,
                Event::HandDealt {
                    seat,
                    cards: self.hand(seat),
                },
            ));
        }
    }

    /// Position au début de la donne en cours, avant toute action : mains de départ, et
    /// en classique la retourne et l'ordre du talon.
    pub(crate) fn deal_start(&self) -> GameState {
        let mut start = GameState::new(self.state.dealer, self.deal_hands);
        start.ruleset = self.state.ruleset;
        if self.deal_turn_up != 0 {
            start.phase = CorePhase::Taking;
            start.turn_up = self.deal_turn_up;
        }
        start
    }

    /// Annonce que `seat` a déclarée dans la donne en cours (ses propres actions).
    fn own_announcement(&self, seat: Seat) -> Option<Announcement> {
        self.deal_actions.iter().find_map(|a| match a.action {
            Action::Announce { announcement } if a.seat == seat => Some(announcement),
            _ => None,
        })
    }

    /// À la clôture des enchères, sous un profil à annonces : à chaque siège, en privé, ce
    /// qu'il pourra annoncer (ANN-03, « proposition privée »).
    fn proposal_events(&self, events: &mut Vec<EventRecord>) {
        if !self.state.has_announcements() {
            return;
        }
        for seat in Seat::ALL {
            let hand = self.state.hands[seat.index() as usize];
            let announcements = proposed(hand, self.state.contract.trump);
            events.push(EventRecord::private(seat, Event::AnnouncementProposed { seat, announcements }));
        }
    }

    /// Belote, pli terminé et, à la fin du premier pli, résolution des annonces, déduits de
    /// l'état avant et après la carte.
    fn play_events(&self, before: &GameState, seat: Seat, events: &mut Vec<EventRecord>) {
        let team = seat.team().index() as usize;
        if self.state.belote[team] != before.belote[team] {
            events.push(EventRecord::public(Event::Belote {
                seat,
                rebelote: self.state.belote[team] >= 2,
            }));
        }
        // TA : une belote par couleur (TRU-03) ; la carte jouée en change au plus une.
        if self.state.contract.trump == TRUMP_ALL {
            for suit in 0..4 {
                let (status, _) = self.state.belote_in_suit(suit);
                if status != before.belote_in_suit(suit).0 {
                    events.push(EventRecord::public(Event::Belote {
                        seat,
                        rebelote: status >= 2,
                    }));
                }
            }
        }
        let done_before = before.tricks_won[0] + before.tricks_won[1];
        let done_after = self.state.tricks_won[0] + self.state.tricks_won[1];
        if done_after > done_before {
            if let Some(trick) = view::completed_tricks(&self.state).pop() {
                events.push(EventRecord::public(Event::TrickWon {
                    number: done_after,
                    trick,
                }));
            }
            if done_after == 1 && self.state.has_announcements() {
                events.push(EventRecord::public(Event::AnnouncementsResolved {
                    retained: view::revealed_announcements(&self.state),
                }));
            }
        }
    }

    fn finish_deal(&mut self, events: &mut Vec<EventRecord>) {
        // Donne passée : aucun contrat (même test que `game_loop::was_passed_out`).
        let voided = self.state.contract.value == 0;
        // Vainqueur de la donne (ARB-09), pour départager une égalité en fin de match.
        let (scores, deal_winner) = if voided {
            ([0, 0], None)
        } else {
            let s = scoring::deal_breakdown(&self.state).expect("le profil du match a un barème");
            let scores = [i32::from(s.credited[0]), i32::from(s.credited[1])];
            (scores, Some(match_end::deal_winner(scores, self.state.contract.team, s.made)))
        };
        self.scores[0] += scores[0];
        self.scores[1] += scores[1];
        let result = DealResult {
            number: self.deal_number,
            dealer: self.dealer(),
            voided,
            scores: ByTeam::new(scores),
        };
        self.results.push(result);
        events.push(EventRecord::public(Event::DealEnded {
            result,
            match_scores: ByTeam::new(self.scores),
        }));
        // Une donne passée ne change aucun total : elle ne termine pas le match.
        let winner = deal_winner.and_then(|last| match_end::match_result(self.ruleset.match_end(), self.scores, last));
        self.stage = match winner.and_then(Team::from_index) {
            Some(team) => {
                events.push(EventRecord::public(Event::MatchEnded {
                    winner: team,
                    match_scores: ByTeam::new(self.scores),
                }));
                Stage::MatchOver(team)
            }
            None => Stage::DealOver,
        };
    }
}

/// Annonces que permet une main (la meilleure et ses ex æquo, ARB-03).
fn proposed(hand: u32, trump: u8) -> Vec<Announcement> {
    let mask = declarable(hand, trump);
    combinations(hand)
        .iter()
        .enumerate()
        .filter(|&(k, _)| mask & 2 << k != 0)
        .filter_map(|(_, c)| crate::legacy::announcement_from_engine(c))
        .collect()
}

/// Déclarations légales du joueur actif : « pas d'annonce », puis ses annonces possibles.
fn declarations(state: &GameState, seat: Seat) -> Vec<Action> {
    let hand = state.hands[seat.index() as usize];
    let mut out = vec![Action::NoAnnouncement];
    out.extend(proposed(hand, state.contract.trump).into_iter().map(|announcement| Action::Announce { announcement }));
    out
}

/// Indice moteur d'une déclaration du joueur actif : [`NO_ANNOUNCEMENT`], ou [`ANNOUNCE`] + le
/// rang de la combinaison parmi celles de sa main ; `None` si elle n'y est pas.
pub(crate) fn declaration_index(state: &GameState, action: Action) -> Option<u8> {
    match action {
        Action::NoAnnouncement => Some(NO_ANNOUNCEMENT),
        Action::Announce { announcement } => {
            let wanted = crate::legacy::announcement_to_engine(announcement);
            let hand = state.hands[state.current_player as usize];
            let k = combinations(hand).iter().position(|c| c == wanted)?;
            Some(ANNOUNCE + k as u8)
        }
        _ => None,
    }
}

/// Indice moteur d'une parole de la prise classique : `None` hors passe, prise, choix.
pub(crate) fn take_index(action: Action) -> Option<u8> {
    match action {
        Action::Pass => Some(TAKE_PASS),
        Action::Take => Some(TAKE),
        Action::ChooseTrump { trump } => Some(CHOOSE_TRUMP + trump.index()),
        _ => None,
    }
}

/// Action de la session pour un indice de prise du moteur.
pub(crate) fn take_action(index: u8) -> Option<Action> {
    match index {
        TAKE_PASS => Some(Action::Pass),
        TAKE => Some(Action::Take),
        i => Some(Action::ChooseTrump {
            trump: crate::types::Suit::from_index(i.checked_sub(CHOOSE_TRUMP)?)?,
        }),
    }
}

/// Mélange les 32 cartes et en donne 8 à chaque siège ; en belote classique, cinq
/// chacun, la retourne et le talon (CLA-01).
pub(crate) fn deal(rng: &mut SplitMix64, dealer: u8, ruleset: &Ruleset) -> GameState {
    let mut cards: [u8; NUM_CARDS] = core::array::from_fn(|i| i as u8);
    rng.shuffle(&mut cards);
    if ruleset.rules().deal == DealPolicy::TurnUp {
        return classic::deal_turn_up(dealer, &cards, ruleset.id());
    }
    let mut hands = [0u32; 4];
    for (i, &card) in cards.iter().enumerate() {
        hands[i / 8] |= card_to_bit(card);
    }
    let mut state = GameState::new(dealer, hands);
    state.ruleset = ruleset.id();
    state
}

#[cfg(test)]
pub(crate) mod tests {
    use colver_core::card::{card_count, CardIter};

    use super::*;

    /// Même match, mais les cartes cachées pour `seat` (mains des trois autres
    /// sièges) redistribuées au hasard, tailles de main conservées.
    fn other_world(m: &Match, seat: Seat, rng: &mut SplitMix64) -> Match {
        let mut world = m.clone();
        let others: Vec<usize> = (0..4).filter(|&s| s != seat.index() as usize).collect();
        let mut pool: Vec<u8> = others.iter().flat_map(|&s| CardIter(m.state.hands[s])).collect();
        rng.shuffle(&mut pool);
        let mut cards = pool.into_iter();
        for &s in &others {
            let size = card_count(m.state.hands[s]);
            world.state.hands[s] = cards.by_ref().take(size as usize).map(card_to_bit).fold(0, |a, b| a | b);
        }
        world
    }

    /// Match sous la coinche de tes règles, options par défaut (profil encore fermé à
    /// `create`).
    pub(crate) fn house_coinche(seed: u64) -> Match {
        use colver_core::ruleset::{Options, Profile};
        let ruleset = Ruleset::for_evaluation(Profile::HouseCoinche, Options::defaults(Profile::HouseCoinche)).unwrap();
        Match::start(ruleset, seed).0
    }

    fn generale(trump: crate::types::Trump) -> Action {
        Action::Bid { contract: crate::types::Contract::Generale { trump } }
    }

    /// Match sous la coinche de tes règles avec générale mais sans TA ni SA.
    fn house_coinche_without_all_no(seed: u64) -> Match {
        use colver_core::ruleset::{Options, Profile};
        let options = Options { all_trump_no_trump: false, ..Options::defaults(Profile::HouseCoinche) };
        Match::start(Ruleset::for_evaluation(Profile::HouseCoinche, options).unwrap(), seed).0
    }

    /// GEN-01 : la session propose la générale (à TA et SA depuis TRU-04, quand le profil
    /// les a), l'applique, annonce le contrat et donne l'entame au déclarant.
    #[test]
    fn generale_is_offered_and_played_under_house_rules() {
        use crate::types::{Contract, Trump};
        let m = house_coinche(7);
        let seat = m.current_player().unwrap();
        let legal = m.legal_actions(seat);
        for trump in Trump::ALL {
            assert!(legal.contains(&generale(trump)), "{trump:?}");
        }
        let mut m = house_coinche_without_all_no(7);
        assert_eq!(m.current_player(), Some(seat));
        for trump in [Trump::AllTrump, Trump::NoTrump] {
            assert!(!m.legal_actions(seat).contains(&generale(trump)));
            let err = m.apply_action(seat, generale(trump), m.revision()).unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidAction);
        }
        let t = m.apply_action(seat, generale(Trump::Hearts), m.revision()).unwrap();
        let contract = t.events.iter().find_map(|e| match &e.event {
            Event::ContractSet { contract } => Some(*contract),
            _ => None,
        });
        let contract = contract.expect("contrat annoncé");
        assert_eq!((contract.contract, contract.bidder), (Contract::Generale { trump: Trump::Hearts }, seat));
        assert_eq!(m.phase(), Phase::Play);
        assert_eq!(m.current_player(), Some(seat), "ARB-07 : le déclarant entame");
        assert_eq!(m.observe(seat).contract.map(|c| c.contract), Some(Contract::Generale { trump: Trump::Hearts }));
    }

    /// GEN-02 : une générale jouée jusqu'au bout est marquée par le barème d'ARB-07.
    #[test]
    fn generale_deal_is_scored() {
        use crate::types::Trump;
        let mut m = house_coinche(3);
        let declarer = m.current_player().unwrap();
        m.apply_action(declarer, generale(Trump::Clubs), m.revision()).unwrap();
        let mut ended = None;
        while m.phase() == Phase::Play {
            let seat = m.current_player().unwrap();
            let card = m.legal_actions(seat)[0];
            let t = m.apply_action(seat, card, m.revision()).unwrap();
            ended = t.events.into_iter().find_map(|e| match e.event {
                Event::DealEnded { result, .. } => Some(result),
                _ => None,
            });
        }
        let result = ended.expect("donne terminée");
        let alone = m.state.tricks_by_player()[declarer.index() as usize] == 8;
        let belote = scoring::deal_breakdown(&m.state).unwrap().belote;
        let (taker, defense) = if declarer.index() % 2 == 0 { (0, 1) } else { (1, 0) };
        let mut expected = [0i32; 2];
        if alone {
            expected[taker] = 662 + i32::from(belote[taker]);
            expected[defense] = i32::from(belote[defense]);
        } else {
            expected[taker] = i32::from(belote[taker]);
            expected[defense] = 662 + i32::from(belote[defense]);
        }
        assert_eq!((result.scores.ns, result.scores.ew), (expected[0], expected[1]));
        assert!(!result.voided);
    }

    /// En générale, le déclarant entame (ARB-07) : les plis terminés de la vue et de
    /// l'événement partent de lui, et chaque gagnant est celui du moteur.
    #[test]
    fn completed_tricks_start_from_the_generale_declarer() {
        use crate::types::Trump;
        let mut m = house_coinche(4);
        // Le premier à parler passe : le déclarant n'est pas celui qui entame d'habitude.
        let first = m.current_player().unwrap();
        m.apply_action(first, Action::Pass, m.revision()).unwrap();
        let declarer = m.current_player().unwrap();
        assert_ne!(declarer.index(), (m.state.dealer + 1) % 4);
        m.apply_action(declarer, generale(Trump::Hearts), m.revision()).unwrap();
        let mut trick_won = None;
        while trick_won.is_none() {
            let seat = m.current_player().unwrap();
            let action = m.legal_actions(seat)[0];
            let t = m.apply_action(seat, action, m.revision()).unwrap();
            trick_won = t.events.into_iter().find_map(|e| match e.event {
                Event::TrickWon { trick, .. } => Some(trick),
                _ => None,
            });
        }
        let trick = trick_won.unwrap();
        assert_eq!(trick.leader, declarer);
        assert_eq!(trick.cards[0].seat, declarer);
        assert_eq!(trick.winner.map(|w| w.index()), m.state.trick_winner_at(0));
        assert_eq!(m.observe(declarer).last_trick, Some(trick));
    }

    /// Sous `upstream_legacy`, la générale reste refusée.
    #[test]
    fn generale_is_refused_under_upstream_legacy() {
        let (mut m, _) = Match::create(UPSTREAM_LEGACY, 7).unwrap();
        let seat = m.current_player().unwrap();
        let before = m.clone();
        let err = m.apply_action(seat, generale(crate::types::Trump::Spades), m.revision()).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidAction);
        assert_eq!(m.revision(), before.revision());
        assert!(m.state == before.state);
    }

    /// TRU-03 : en TA, chaque paire Dame-Roi a sa belote, ses deux événements et sa
    /// ligne dans la vue — ici quatre chez Est. Les enchères TA attendent TRU-04 :
    /// l'état de jeu est posé à la main.
    #[test]
    fn all_trump_belotes_are_announced_suit_by_suit() {
        use colver_core::state::Contract as CoreContract;
        let mut m = house_coinche(1);
        let bits = |list: &[u8]| list.iter().fold(0u32, |a, &c| a | card_to_bit(c));
        let north = bits(&[0, 1, 2, 3, 6, 7, 8, 9]);
        let east = bits(&[4, 5, 12, 13, 20, 21, 28, 29]);
        let south = bits(&[10, 11, 14, 15, 16, 17, 18, 19]);
        let mut state = GameState::new(0, [north, east, south, !(north | east | south)]);
        state.ruleset = m.state.ruleset;
        state.phase = CorePhase::Playing;
        state.contract = CoreContract { trump: TRUMP_ALL, value: 8, team: 1, coinche: 0 };
        state.last_bidder = 1;
        state.trick_lead = 1;
        state.current_player = 1;
        m.state = state;

        let mut belotes = Vec::new();
        // 32 cartes, et au premier pli les déclarations d'annonces du profil (ANN-03).
        while m.phase() == Phase::Play {
            let seat = m.current_player().unwrap();
            let card = m.legal_actions(seat)[0];
            let t = m.apply_action(seat, card, m.revision()).unwrap();
            belotes.extend(t.events.iter().filter_map(|e| match e.event {
                Event::Belote { seat, rebelote } => Some((seat, rebelote)),
                _ => None,
            }));
            let announced = belotes.iter().filter(|b| !b.1).count();
            assert_eq!(view::belotes(&m.state).len(), announced, "une ligne par belote annoncée");
        }
        let east = Seat::from_index(1).unwrap();
        assert_eq!(belotes.iter().filter(|&&b| b == (east, false)).count(), 4, "{belotes:?}");
        assert_eq!(belotes.iter().filter(|&&b| b == (east, true)).count(), 4, "{belotes:?}");
        assert_eq!(belotes.len(), 8);
        let views = view::belotes(&m.state);
        assert_eq!(views, vec![view::BeloteView { seat: east, rebelote: true }; 4]);
    }

    /// T05 (TRU-04) : les enchères TA et SA ne sont proposées, et acceptées, que si le
    /// profil les a.
    #[test]
    fn all_trump_and_no_trump_bids_follow_the_profile() {
        use crate::types::{Contract, Trump};
        let forms = |trump| {
            [
                Action::Bid { contract: Contract::Points { value: 80, trump } },
                Action::Bid { contract: Contract::Points { value: 160, trump } },
                Action::Bid { contract: Contract::Capot { trump } },
                generale(trump),
            ]
        };
        let with = house_coinche(5);
        let seat = with.current_player().unwrap();
        for trump in [Trump::AllTrump, Trump::NoTrump] {
            for action in forms(trump) {
                assert!(with.legal_actions(seat).contains(&action), "{action:?}");
            }
        }
        let (legacy, _) = Match::create(UPSTREAM_LEGACY, 5).unwrap();
        for mut m in [house_coinche_without_all_no(5), legacy] {
            let seat = m.current_player().unwrap();
            for trump in [Trump::AllTrump, Trump::NoTrump] {
                for action in forms(trump) {
                    assert!(!m.legal_actions(seat).contains(&action), "{action:?}");
                    let before = m.clone();
                    let err = m.apply_action(seat, action, m.revision()).unwrap_err();
                    assert_eq!(err.code, ErrorCode::InvalidAction);
                    assert!(m.state == before.state && m.revision() == before.revision());
                }
            }
        }
    }

    /// TRU-04 : un contrat TA s'annonce, se joue et se marque de bout en bout.
    #[test]
    fn an_all_trump_contract_is_played_and_scored() {
        use crate::types::{Contract, Trump};
        let mut m = house_coinche(9);
        let taker = m.current_player().unwrap();
        let bid = Action::Bid { contract: Contract::Points { value: 90, trump: Trump::AllTrump } };
        m.apply_action(taker, bid, m.revision()).unwrap();
        let mut contract = None;
        for _ in 0..3 {
            let seat = m.current_player().unwrap();
            let t = m.apply_action(seat, Action::Pass, m.revision()).unwrap();
            contract = contract.or(t.events.iter().find_map(|e| match &e.event {
                Event::ContractSet { contract } => Some(*contract),
                _ => None,
            }));
        }
        let contract = contract.expect("contrat annoncé");
        assert_eq!((contract.contract, contract.bidder), (Contract::Points { value: 90, trump: Trump::AllTrump }, taker));
        assert_eq!(m.observe(taker).contract.map(|c| c.contract), Some(contract.contract));
        let mut ended = None;
        while m.phase() == Phase::Play {
            let seat = m.current_player().unwrap();
            let card = m.legal_actions(seat)[0];
            let t = m.apply_action(seat, card, m.revision()).unwrap();
            ended = ended.or(t.events.into_iter().find_map(|e| match e.event {
                Event::DealEnded { result, .. } => Some(result),
                _ => None,
            }));
        }
        let result = ended.expect("donne terminée");
        let breakdown = scoring::deal_breakdown(&m.state).unwrap();
        assert_eq!((result.scores.ns, result.scores.ew), (i32::from(breakdown.credited[0]), i32::from(breakdown.credited[1])));
        assert_eq!(breakdown.trick_points[0] + breakdown.trick_points[1], 162);
    }

    /// T13 : deux mondes qui ne diffèrent que par les cartes cachées d'un siège
    /// donnent à ce siège la même vue et les mêmes actions légales.
    #[test]
    fn views_depend_only_on_own_hand_and_public_information() {
        views_depend_only_on_own_hand(12, |seed| Match::create(UPSTREAM_LEGACY, seed).unwrap().0);
    }

    /// T13 étendu aux annonces (ANN-03) : sous `house_coinche`, déclarations comprises. Les
    /// matchs y finissent plus vite (générale, TA) : plus de graines pour autant de mondes.
    #[test]
    fn views_with_announcements_depend_only_on_own_hand_and_public_information() {
        views_depend_only_on_own_hand(16, house_coinche);
    }

    fn views_depend_only_on_own_hand(seeds: u64, new_match: fn(u64) -> Match) {
        let mut rng = SplitMix64::new(0x7E13);
        let (mut worlds_checked, mut worlds_different) = (0u32, 0u32);
        for seed in 0..seeds {
            let mut m = new_match(seed);
            for _ in 0..300 {
                if m.phase() == Phase::MatchOver {
                    break;
                }
                for seat in Seat::ALL {
                    for _ in 0..2 {
                        let world = other_world(&m, seat, &mut rng);
                        worlds_checked += 1;
                        if world.state.hands != m.state.hands {
                            worlds_different += 1;
                        }
                        assert_eq!(m.observe(seat), world.observe(seat), "fuite pour {seat:?}");
                        assert_eq!(m.legal_actions(seat), world.legal_actions(seat));
                    }
                }
                let rev = m.revision();
                if m.phase() == Phase::DealOver {
                    m.start_next_deal(rev).unwrap();
                } else {
                    let seat = m.current_player().unwrap();
                    let legal = m.legal_actions(seat);
                    let action = legal[rng.below(legal.len() as u64) as usize];
                    m.apply_action(seat, action, rev).unwrap();
                }
            }
        }
        assert!(worlds_checked > 10_000, "{worlds_checked}");
        assert!(worlds_different * 10 > worlds_checked * 8, "{worlds_different}/{worlds_checked}");
    }

    // ---- Annonces (ANN-03) ----

    use crate::types::{Announcement, Nature, Rank, Suit};
    use crate::view::{AnnouncementView, RevealedAnnouncement};

    /// Événements d'une transition, avec leurs destinataires.
    fn records(t: &Transition) -> Vec<(crate::event::Audience, Event)> {
        t.events.iter().map(|r| (r.audience, r.event.clone())).collect()
    }

    fn seat(i: u8) -> Seat {
        Seat::from_index(i).unwrap()
    }

    /// T07 et ce que voit chaque siège à chaque étape : déclarations avant la première carte,
    /// nature seule pour les autres, résolution à la fin du premier pli, révélation des
    /// seules annonces retenues.
    #[test]
    fn announcements_are_declared_resolved_and_revealed() {
        use crate::event::Audience;
        use colver_core::state::Contract as CoreContract;
        let mut m = house_coinche(1);
        let bits = |list: &[u8]| list.iter().fold(0u32, |a, &c| a | card_to_bit(c));
        // Nord : carré de valets (et tierce 7-8-9 à pique, moins forte). Est : tierce 7-8-9 à
        // carreau. Sud : tierce 7-8-9 à trèfle. Ouest : rien.
        let north = bits(&[3, 11, 19, 27, 0, 1, 2, 31]);
        let east = bits(&[16, 17, 18, 8, 9, 28, 29, 23]);
        let south = bits(&[24, 25, 26, 10, 14, 12, 7, 6]);
        let mut state = GameState::new(3, [north, east, south, !(north | east | south)]);
        state.ruleset = m.state.ruleset;
        state.phase = CorePhase::Playing;
        state.contract = CoreContract { trump: 1, value: 8, team: 0, coinche: 0 };
        state.trick_lead = 0;
        state.current_player = 0;
        m.state = state;

        let jacks = Announcement::Square { rank: Rank::Jack };
        let tierce = |suit| Announcement::Run { suit, length: 3, high: Rank::Nine };
        let announce = |announcement| Action::Announce { announcement };
        let expected: [(Vec<Action>, Action, Option<Nature>); 4] = [
            (vec![Action::NoAnnouncement, announce(jacks)], announce(jacks), Some(Nature::Carre)),
            (vec![Action::NoAnnouncement, announce(tierce(Suit::Diamonds))], announce(tierce(Suit::Diamonds)), Some(Nature::Tierce)),
            (vec![Action::NoAnnouncement, announce(tierce(Suit::Clubs))], announce(tierce(Suit::Clubs)), Some(Nature::Tierce)),
            (vec![Action::NoAnnouncement], Action::NoAnnouncement, None),
        ];
        for (i, (legal, choice, nature)) in expected.into_iter().enumerate() {
            let who = seat(i as u8);
            assert_eq!(m.current_player(), Some(who));
            assert_eq!(m.legal_actions(who), legal, "la meilleure annonce ou rien");
            // Une carte avant la déclaration est refusée, sans rien changer.
            let card = Action::PlayCard { card: m.hand(who)[0] };
            let before = m.clone();
            assert_eq!(m.apply_action(who, card, m.revision()).unwrap_err().code, ErrorCode::InvalidAction);
            assert_eq!(m, before);
            // La déclaration : l'action en privé, la nature seule en public.
            let t = m.apply_action(who, choice, m.revision()).unwrap();
            assert_eq!(
                records(&t),
                vec![
                    (Audience::Seat(who), Event::PlayerActed { seat: who, action: choice }),
                    (Audience::Public, Event::AnnouncementDeclared { seat: who, nature }),
                ]
            );
            // Chacun voit la nature ; l'annonce en entier, seulement l'auteur.
            for viewer in Seat::ALL {
                let line = m.observe(viewer).announcements.into_iter().find(|a| a.seat == who).unwrap();
                let own = match choice {
                    Action::Announce { announcement } if viewer == who => Some(announcement),
                    _ => None,
                };
                assert_eq!(line, AnnouncementView { seat: who, nature, announcement: own, retained: None, points: None });
                assert!(m.observe(viewer).bids.iter().all(|b| b.action.is_bid()));
            }
            if i < 3 {
                let card = m.legal_actions(who)[0];
                assert!(matches!(card, Action::PlayCard { .. }), "déclaration faite, la carte");
                m.apply_action(who, card, m.revision()).unwrap();
            }
        }

        // Dernière carte du premier pli : résolution. Nord-Sud a la meilleure annonce et
        // valide les deux siennes ; la tierce d'Est est perdue, jamais montrée.
        let card = m.legal_actions(seat(3))[0];
        let t = m.apply_action(seat(3), card, m.revision()).unwrap();
        let resolved = t.events.iter().find_map(|r| match &r.event {
            Event::AnnouncementsResolved { retained } => Some((r.audience, retained.clone())),
            _ => None,
        });
        let cards = |list: &[u8]| list.iter().filter_map(|&c| Card::from_index(c)).collect::<Vec<_>>();
        let revealed = vec![
            RevealedAnnouncement { seat: seat(0), announcement: jacks, cards: cards(&[3, 11, 19, 27]), points: 200 },
            RevealedAnnouncement { seat: seat(2), announcement: tierce(Suit::Clubs), cards: cards(&[24, 25, 26]), points: 20 },
        ];
        assert_eq!(resolved, Some((Audience::Public, revealed)));
        for viewer in Seat::ALL {
            let lines = m.observe(viewer).announcements;
            let east_own = (viewer == seat(1)).then_some(tierce(Suit::Diamonds));
            assert_eq!(
                lines,
                vec![
                    AnnouncementView { seat: seat(0), nature: Some(Nature::Carre), announcement: Some(jacks), retained: Some(true), points: Some(200) },
                    AnnouncementView { seat: seat(1), nature: Some(Nature::Tierce), announcement: east_own, retained: Some(false), points: None },
                    AnnouncementView { seat: seat(2), nature: Some(Nature::Tierce), announcement: Some(tierce(Suit::Clubs)), retained: Some(true), points: Some(20) },
                    AnnouncementView { seat: seat(3), nature: None, announcement: None, retained: None, points: None },
                ],
                "vue de {viewer:?}"
            );
        }
        // Plus aucune déclaration au deuxième pli.
        let next = m.current_player().unwrap();
        let before = m.clone();
        assert_eq!(m.apply_action(next, Action::NoAnnouncement, m.revision()).unwrap_err().code, ErrorCode::InvalidAction);
        assert_eq!(m, before);

        // ANN-04 : la donne marque les 220 points d'annonces de Nord-Sud s'ils réussissent,
        // rien s'ils chutent ; Est-Ouest n'a rien de retenu.
        let mut ended = None;
        while m.phase() == Phase::Play {
            let seat = m.current_player().unwrap();
            let action = m.legal_actions(seat)[0];
            let t = m.apply_action(seat, action, m.revision()).unwrap();
            ended = ended.or(t.events.into_iter().find_map(|e| match e.event {
                Event::DealEnded { result, .. } => Some(result),
                _ => None,
            }));
        }
        let b = scoring::deal_breakdown(&m.state).unwrap();
        assert_eq!(b.announcements, if b.made { [220, 0] } else { [0, 0] });
        let result = ended.expect("donne terminée");
        assert_eq!((result.scores.ns, result.scores.ew), (i32::from(b.credited[0]), i32::from(b.credited[1])));
        if b.made {
            assert_eq!(b.credited[0], b.trick_points[0] + 80 + 220 + b.belote[0]);
        }
    }

    /// À la clôture des enchères, chaque siège reçoit en privé ce qu'il pourra annoncer ;
    /// pendant les enchères, une déclaration est hors phase.
    #[test]
    fn announcement_proposals_are_private() {
        use crate::event::Audience;
        use crate::types::{Contract, Trump};
        let mut with_announcement = 0;
        for seed in 0..30 {
            let mut m = house_coinche(seed);
            let opener = m.current_player().unwrap();
            let before = m.clone();
            assert_eq!(m.apply_action(opener, Action::NoAnnouncement, m.revision()).unwrap_err().code, ErrorCode::WrongPhase);
            assert_eq!(m, before);
            let bid = Action::Bid { contract: Contract::Points { value: 80, trump: Trump::Spades } };
            let mut t = m.apply_action(opener, bid, m.revision()).unwrap();
            for _ in 0..3 {
                let seat = m.current_player().unwrap();
                t = m.apply_action(seat, Action::Pass, m.revision()).unwrap();
            }
            let proposals: Vec<_> = records(&t)
                .into_iter()
                .filter_map(|(audience, e)| match e {
                    Event::AnnouncementProposed { seat, announcements } => Some((audience, seat, announcements)),
                    _ => None,
                })
                .collect();
            assert_eq!(proposals.len(), 4);
            for (audience, who, announcements) in proposals {
                assert_eq!(audience, Audience::Seat(who));
                assert_eq!(announcements, proposed(m.state.hands[who.index() as usize], 0));
                with_announcement += usize::from(!announcements.is_empty());
            }
            // La première à déclarer est celle qui entame, avec les annonces proposées.
            let leader = m.current_player().unwrap();
            let offered = proposed(m.state.hands[leader.index() as usize], 0);
            let mut legal = vec![Action::NoAnnouncement];
            legal.extend(offered.into_iter().map(|announcement| Action::Announce { announcement }));
            assert_eq!(m.legal_actions(leader), legal);
        }
        assert!(with_announcement > 10, "{with_announcement}");
    }

    // ── CLA-01 : prise de la belote classique ──

    /// Match de belote classique (profil encore fermé à `create`).
    fn house_classic(seed: u64) -> Match {
        use colver_core::ruleset::{Options, Profile};
        Match::start(Ruleset::for_evaluation(Profile::HouseClassic, Options::defaults(Profile::HouseClassic)).unwrap(), seed).0
    }

    fn act(m: &mut Match, seat: Seat, action: Action) -> Result<Transition, SessionError> {
        let revision = m.revision;
        m.apply_action(seat, action, revision)
    }

    fn code(r: Result<Transition, SessionError>) -> ErrorCode {
        r.unwrap_err().code
    }

    /// Cartes de la donne qu'aucun siège ne voit pendant la prise.
    fn talon_codes(m: &Match) -> Vec<String> {
        CardIter(classic::talon(&m.state)).map(|c| Card::from_index(c).unwrap().to_string()).collect()
    }

    /// T10 côté session : cinq cartes, retourne publique, deux tours de parole, et la vue
    /// de chacun ne contient aucune carte du talon.
    #[test]
    fn classic_deal_starts_with_five_cards_and_a_public_turned_card() {
        let (m, t) = Match::start(
            Ruleset::for_evaluation(
                colver_core::ruleset::Profile::HouseClassic,
                colver_core::ruleset::Options::defaults(colver_core::ruleset::Profile::HouseClassic),
            )
            .unwrap(),
            11,
        );
        let turned = Card::from_index(m.state.turned_card().unwrap()).unwrap();
        assert!(matches!(t.public_events()[0], Event::DealStarted { turned_card: Some(c), .. } if c == turned));
        assert_eq!(m.phase(), Phase::TakeRound1);
        let first = m.current_player().unwrap();
        assert_eq!(first, m.dealer().next());
        let talon = talon_codes(&m);
        assert_eq!(talon.len(), 11);
        for seat in Seat::ALL {
            let view = m.observe(seat);
            assert_eq!(view.own_hand.len(), 5);
            assert_eq!(view.turned_card, Some(turned));
            assert!(view.contract.is_none());
            let json = serde_json::to_string(&view).unwrap();
            for code in &talon {
                assert!(!json.contains(&format!("\"{code}\"")), "{seat:?} voit {code} du talon");
            }
            let expected = if seat == first { vec![Action::Pass, Action::Take] } else { vec![] };
            assert_eq!(m.legal_actions(seat), expected);
        }
        let hands: Vec<Event> = t.events_for(first);
        assert!(hands.iter().any(|e| matches!(e, Event::HandDealt { cards, .. } if cards.len() == 5)));
    }

    #[test]
    fn classic_taking_rounds_refuse_what_they_do_not_allow() {
        let mut m = house_classic(12);
        let turned_suit = crate::types::Suit::from_index(colver_core::card::card_suit_u8(m.state.turned_card().unwrap())).unwrap();
        let first = m.current_player().unwrap();
        let before = m.clone();
        // Pas son tour, mauvaise phase, forme d'enchère ou de second tour : refusés, sans effet.
        assert_eq!(code(act(&mut m, first.next(), Action::Take)), ErrorCode::NotYourTurn);
        assert_eq!(code(act(&mut m, first, Action::PlayCard { card: Card::from_index(0).unwrap() })), ErrorCode::WrongPhase);
        let bid = Action::Bid { contract: crate::types::Contract::Points { value: 80, trump: crate::types::Trump::Hearts } };
        assert_eq!(code(act(&mut m, first, bid)), ErrorCode::InvalidAction);
        assert_eq!(code(act(&mut m, first, Action::ChooseTrump { trump: turned_suit })), ErrorCode::InvalidAction);
        assert_eq!(code(act(&mut m, first, Action::Coinche)), ErrorCode::InvalidAction);
        assert_eq!(m, before);

        let mut seat = first;
        for _ in 0..4 {
            act(&mut m, seat, Action::Pass).unwrap();
            seat = seat.next();
        }
        assert_eq!(m.phase(), Phase::TakeRound2);
        let expected: Vec<Action> = std::iter::once(Action::Pass)
            .chain(crate::types::Suit::ALL.into_iter().filter(|&s| s != turned_suit).map(|trump| Action::ChooseTrump { trump }))
            .collect();
        assert_eq!(m.legal_actions(seat), expected);
        assert_eq!(code(act(&mut m, seat, Action::Take)), ErrorCode::InvalidAction);
        assert_eq!(code(act(&mut m, seat, Action::ChooseTrump { trump: turned_suit })), ErrorCode::InvalidAction);
        assert_eq!(m.observe(seat).bids.len(), 4, "les passes du premier tour sont publiques");
    }

    /// Prise au second tour : contrat, donne complémentaire remise en privé, retourne chez
    /// le preneur, et le jeu commence à gauche du donneur.
    #[test]
    fn classic_take_completes_the_deal() {
        let mut m = house_classic(13);
        let turned = Card::from_index(m.state.turned_card().unwrap()).unwrap();
        let other = crate::types::Suit::ALL.into_iter().find(|&s| s != turned.suit).unwrap();
        let mut seat = m.current_player().unwrap();
        for _ in 0..5 {
            act(&mut m, seat, Action::Pass).unwrap();
            seat = seat.next();
        }
        let taker = seat;
        let t = act(&mut m, taker, Action::ChooseTrump { trump: other }).unwrap();
        assert_eq!(m.phase(), Phase::Play);
        let contract = m.observe(Seat::North).contract.unwrap();
        assert_eq!((contract.contract, contract.bidder), (crate::types::Contract::Take { trump: other.into() }, taker));
        assert!(t.public_events().iter().any(|e| matches!(e, Event::ContractSet { .. })));
        for s in Seat::ALL {
            let hand = m.hand(s);
            assert_eq!(hand.len(), 8);
            let dealt: Vec<Event> = t.events_for(s);
            assert!(dealt.iter().any(|e| matches!(e, Event::HandDealt { seat, cards } if *seat == s && *cards == hand)));
            let others = t.events_for(s.next());
            assert!(!others.iter().any(|e| matches!(e, Event::HandDealt { seat, .. } if *seat == s)), "main privée");
            assert_eq!(m.observe(s).turned_card, Some(turned));
        }
        assert!(m.hand(taker).contains(&turned));
        assert_eq!(m.current_player(), Some(m.dealer().next()));
    }

    /// Huit passes : donne annulée, 0-0, donneur suivant, nouvelle retourne.
    #[test]
    fn classic_deal_is_voided_after_eight_passes() {
        let mut m = house_classic(14);
        let dealer = m.dealer();
        let mut seat = m.current_player().unwrap();
        for _ in 0..8 {
            act(&mut m, seat, Action::Pass).unwrap();
            seat = seat.next();
        }
        assert_eq!(m.phase(), Phase::DealOver);
        let result = m.deal_results()[0];
        assert!(result.voided);
        assert_eq!((result.scores.ns, result.scores.ew), (0, 0));
        let revision = m.revision;
        m.start_next_deal(revision).unwrap();
        assert_eq!((m.phase(), m.dealer()), (Phase::TakeRound1, dealer.next()));
        assert!(m.observe(Seat::South).turned_card.is_some());
    }

    /// Snapshot de confiance pendant la prise et pendant le jeu : la restauration refait la
    /// même donne, talon compris ; un talon manquant ou en trop est refusé.
    #[test]
    fn classic_snapshots_restore_the_talon() {
        let mut m = house_classic(15);
        let mut seat = m.current_player().unwrap();
        for step in 0..14 {
            let snapshot = m.snapshot();
            assert_eq!(snapshot.talon.len(), 11);
            assert!(snapshot.turned_card.is_some());
            let json = serde_json::to_string(&snapshot).unwrap();
            let restore = |s: &crate::snapshot::TrustedSnapshot| Match::restore_with(s, m.ruleset.clone());
            let restored = restore(&serde_json::from_str(&json).unwrap()).unwrap();
            assert_eq!(restored, m, "étape {step}");
            let mut broken = snapshot.clone();
            broken.talon.pop();
            assert_eq!(restore(&broken).unwrap_err().code, ErrorCode::InvalidSnapshot);
            let mut broken = snapshot.clone();
            broken.turned_card = None;
            assert_eq!(restore(&broken).unwrap_err().code, ErrorCode::InvalidSnapshot);
            let mut broken = snapshot.clone();
            broken.talon[0] = broken.hands.north[0];
            assert_eq!(restore(&broken).unwrap_err().code, ErrorCode::InvalidSnapshot, "carte en double");
            // Le profil reste fermé à la restauration publique.
            assert_eq!(Match::restore(&snapshot).unwrap_err().code, ErrorCode::UnsupportedRuleset);
            // Deux passes puis la prise, puis des cartes.
            let action = match m.phase() {
                Phase::TakeRound1 if step == 2 => Action::Take,
                Phase::TakeRound1 => Action::Pass,
                _ => m.legal_actions(seat)[0],
            };
            act(&mut m, seat, action).unwrap();
            seat = m.current_player().unwrap();
        }
        assert_eq!(m.phase(), Phase::Play);
        // Une coinche n'a ni retourne ni talon.
        let s = house_coinche(3).snapshot();
        assert!(s.turned_card.is_none() && s.talon.is_empty());
    }

    /// CLA-03 : des bots jouent des donnes classiques entières dans la session, prise
    /// comprise. Le bot de secours de tes règles (spec `house_coinche_fallback`) décide par
    /// son joueur principal ; le bot heuristique par son secours ; jamais « premier légal ».
    #[test]
    fn bots_play_classic_deals() {
        use crate::bots::{Bot, DecisionSource};
        let spec = include_str!("../../arena/bots/house_coinche_fallback.toml");
        let mut taken = 0;
        for seed in 40..52 {
            let mut m = house_classic(seed);
            let mut bots: Vec<Bot> = Seat::ALL
                .into_iter()
                .map(|s| if s.index() % 2 == 0 { Bot::from_toml(s, spec, std::time::Duration::from_secs(5)) } else { Bot::heuristic(s) })
                .collect();
            while m.stage == Stage::InDeal {
                let seat = m.current_player().unwrap();
                let decision = bots[seat.index() as usize].decide(&m).unwrap();
                assert!(m.legal_actions(seat).contains(&decision.action));
                let primary = seat.index() % 2 == 0;
                match decision.source {
                    DecisionSource::Forced | DecisionSource::Rule => {}
                    DecisionSource::Primary => assert!(primary),
                    DecisionSource::Fallback(_) => assert!(!primary, "secours pour le bot à spec"),
                    other => panic!("{other:?}"),
                }
                act(&mut m, seat, decision.action).unwrap();
            }
            taken += usize::from(!m.deal_results()[0].voided);
        }
        assert!(taken >= 8, "{taken} / 12");
    }

    /// CLA-02 : une donne classique se joue jusqu'au bout dans la session et se marque.
    #[test]
    fn classic_deal_is_played_and_scored() {
        for seed in 20..30 {
            let mut m = house_classic(seed);
            let mut seat = m.current_player().unwrap();
            act(&mut m, seat, Action::Take).unwrap();
            while m.phase() == Phase::Play {
                seat = m.current_player().unwrap();
                let action = m.legal_actions(seat)[0];
                act(&mut m, seat, action).unwrap();
            }
            let result = m.deal_results()[0];
            assert!(!result.voided);
            assert!(result.scores.ns + result.scores.ew >= 162, "{result:?}");
            assert_eq!((m.score(Team::Ns), m.score(Team::Ew)), (result.scores.ns, result.scores.ew));
        }
    }

    /// CLA-04 : classique avec annonces dans la session. Après la prise, chaque siège reçoit
    /// en privé ses annonces possibles ; au premier pli, chacun déclare avant sa carte ; la
    /// donne se marque avec les annonces retenues.
    #[test]
    fn classic_with_announcements_declares_on_the_first_trick() {
        use colver_core::ruleset::{Options, Profile};
        use crate::bots::Bot;
        let profile = Profile::HouseClassicAnnouncements;
        let mut declared = 0;
        for seed in 60..72 {
            let mut m = Match::start(Ruleset::for_evaluation(profile, Options::defaults(profile)).unwrap(), seed).0;
            let mut bots: Vec<Bot> = Seat::ALL.into_iter().map(Bot::heuristic).collect();
            while m.stage == Stage::InDeal {
                let seat = m.current_player().unwrap();
                let decision = bots[seat.index() as usize].decide(&m).unwrap();
                let taking = matches!(m.phase(), Phase::TakeRound1 | Phase::TakeRound2);
                let t = act(&mut m, seat, decision.action).unwrap();
                if taking && m.phase() == Phase::Play {
                    for s in Seat::ALL {
                        assert!(t.events_for(s).iter().any(|e| matches!(e, Event::AnnouncementProposed { seat, .. } if *seat == s)));
                    }
                }
                declared += usize::from(decision.action.is_declaration());
            }
        }
        assert!(declared >= 32, "{declared}");
    }
}

