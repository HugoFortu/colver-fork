//! Match validé : la seule façon de faire avancer une partie.
//!
//! Chaque opération vérifie, dans cet ordre, la fin de match, la révision, la
//! phase, le siège et la légalité, **avant** toute mutation. Une opération refusée
//! ne change ni l'état, ni le générateur, ni l'historique, ni la révision.
//! Aucune entrée ne peut faire paniquer l'API.

use colver_core::bid_schema::{apply_bid, legal_bid_mask};
use colver_core::card::{card_to_bit, NUM_CARDS};
use colver_core::{match_end, scoring};
use colver_core::ruleset::Ruleset;
use colver_core::state::{GameState, Phase as CorePhase, TRUMP_ALL};

use crate::error::{ErrorCode, SessionError};
use crate::event::{Event, EventRecord, Transition};
use crate::legacy::LegacyAction;
use crate::rng::SplitMix64;
use crate::types::{Action, Card, Phase, Seat, Team};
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
            bids: self
                .deal_actions
                .iter()
                .copied()
                .filter(|a| !matches!(a.action, Action::PlayCard { .. }))
                .collect(),
            contract: view::contract_view(state),
            current_trick: view::current_trick(state),
            last_trick: view::completed_tricks(state).pop(),
            tricks_won: ByTeam::new([i32::from(state.tricks_won[0]), i32::from(state.tricks_won[1])]),
            trick_points: ByTeam::new([i32::from(state.points[0]), i32::from(state.points[1])]),
            belotes: view::belotes(state),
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
    /// `INVALID_ACTION` (illégale, carte absente de la main, ou non représentable
    /// par le profil). En cas d'erreur, rien ne change.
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
        let in_bidding = self.state.phase == CorePhase::Bidding;
        let is_bid_action = !matches!(action, Action::PlayCard { .. });
        if in_bidding != is_bid_action {
            return Err(ErrorCode::WrongPhase.into());
        }
        if self.current_player() != Some(seat) {
            return Err(ErrorCode::NotYourTurn.into());
        }
        // Une enchère se valide sur le masque v2 : une forme que le profil ne permet pas
        // (TA/SA ou générale sans l'option) est refusée ici. Une carte, sur le masque de
        // jeu du moteur.
        let index = if in_bidding {
            match action.to_bid_index_v2() {
                Some(i) if legal_bid_mask(&self.state).contains(i) => i,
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
        if in_bidding {
            apply_bid(&mut self.state, index).expect("enchère validée sur le masque v2");
        } else {
            self.state.step(index);
        }
        let mut events = vec![EventRecord::public(Event::PlayerActed { seat, action })];
        self.deal_actions.push(SeatAction { seat, action });
        if in_bidding {
            if self.state.phase == CorePhase::Playing {
                if let Some(contract) = view::contract_view(&self.state) {
                    events.push(EventRecord::public(Event::ContractSet { contract }));
                }
            }
        } else {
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

    /// Événements d'une donne qui commence : annonce publique, main privée par siège.
    fn deal_events(&self) -> Vec<EventRecord> {
        let mut events = vec![EventRecord::public(Event::DealStarted {
            deal_number: self.deal_number,
            dealer: self.dealer(),
        })];
        for seat in Seat::ALL {
            events.push(EventRecord::private(
                seat,
                Event::HandDealt {
                    seat,
                    cards: self.hand(seat),
                },
            ));
        }
        events
    }

    /// Belote et pli terminé, déduits de l'état avant et après la carte.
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

/// Mélange les 32 cartes et en donne 8 à chaque siège.
pub(crate) fn deal(rng: &mut SplitMix64, dealer: u8, ruleset: &Ruleset) -> GameState {
    let mut cards: [u8; NUM_CARDS] = core::array::from_fn(|i| i as u8);
    rng.shuffle(&mut cards);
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
        for _ in 0..32 {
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
        let mut rng = SplitMix64::new(0x7E13);
        let (mut worlds_checked, mut worlds_different) = (0u32, 0u32);
        for seed in 0..12u64 {
            let (mut m, _) = Match::create(UPSTREAM_LEGACY, seed).unwrap();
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
}
