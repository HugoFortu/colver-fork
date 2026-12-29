//! Deal scoring: "points faits + points demandés" mode (FFB section 9.1).
//!
//! A coinche multiplier applies to the **contract value only**, never to the base.
//!
//! **Contrat réussi** (taker points + belote >= contract value, or 8 tricks if capot):
//! - Standard: preneurs = their points + contrat + their belote; défense = their points + their belote.
//! - Contré: preneurs = `TOTAL_PTS` (`CAPOT_PTS` si capot réalisé) + contrat×2 + toute belote; défense 0.
//! - Surcontré: same with contrat×3.
//!
//! **Chute** (taker points < contract value, or fewer than 8 tricks for capot):
//! - Preneurs 0. Défense = `TOTAL_PTS` + contrat×mult + toute belote — the defense takes the
//!   contract *and* every card point of the deal, whatever the actual trick split.
//!
//! Contract value = bid × 10, or 250 for capot (a regular contract, not a flat bonus).
//!
//! Belote: on a chute, or under a coinche, all of it goes to the winning side.
//!
//! **Scores are exact — nothing is rounded** (changed 2026-07-31). The FFB rounds the marque to
//! the nearest 10 (§9.2), but this engine and the web score sheet both keep the raw sum, so a
//! donne marks the same number everywhere. This is what makes `TOTAL_PTS` visible: a chute now
//! marks 162 + contrat, not 160 + contrat.
//!
//! # Politiques de score (RUL-02)
//!
//! Le barème ci-dessus est celui du profil `upstream_legacy`. Depuis RUL-02 il n'est
//! plus qu'une [`ScoringPolicy`] parmi d'autres : [`score_deal`] lit le **résultat
//! brut** d'une donne ([`DealOutcome`] : contrat, points de plis, capot ou générale,
//! belotes, annonces retenues) et rend un [`ScoreBreakdown`] (réussite, valeur du
//! contrat, multiplicateur, primes, points crédités par camp). C'est le seul endroit
//! où une donne se marque : [`compute_deal_score`], [`deal_score_delta`] (IS-DD) et
//! [`contract_made`] y passent tous, avec la politique du profil de l'état
//! (`GameState::ruleset`). Chaque profil de tes règles a son barème depuis CLA-02 ;
//! [`ScoringError::NotImplemented`] reste pour une politique future déclarée avant son ticket.

use core::fmt;

use crate::ruleset::ScoringPolicy;
use crate::state::*;

/// Every card point of a deal, dix de der (10) included.
pub const TOTAL_PTS: i16 = 162;
/// Same total when the taker wins all 8 tricks — dix de der is worth 100 on a capot.
pub const CAPOT_PTS: i16 = 252;
/// Écart entre les deux : la prime d'un capot (dix de der à 100 au lieu de 10).
const CAPOT_BONUS: i16 = CAPOT_PTS - TOTAL_PTS;

/// Result of scoring a deal.
#[derive(Debug, Clone, Copy)]
pub struct DealScore {
    pub scores: [i16; 2], // [NS, EW] — can be negative conceptually but we use signed for flexibility
}

// ── Résultat brut d'une donne ──

/// Nature du contrat, telle que le barème la lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContractKind {
    /// Contrat en points, avec sa valeur (80, 90…). Sous `upstream_legacy`, 0 désigne
    /// une donne sans contrat.
    Points(u16),
    /// Capot annoncé, avec sa valeur : 250 en coinche, 260 en contrée.
    Capot(u16),
    /// Générale annoncée (C = 500, ARB-07).
    Generale,
    /// Belote classique : prise d'une couleur, sans valeur annoncée.
    Take,
}

/// Niveau de contre. Le facteur appliqué dépend de la politique : ×2 puis ×3 sous
/// `upstream_legacy`, ×2 puis ×4 en maison (M du §7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Doubling {
    None,
    Coinche,
    Surcoinche,
}

impl Doubling {
    /// Depuis `Contract::coinche` (0, 1, 2).
    pub const fn from_level(level: u8) -> Option<Doubling> {
        match level {
            0 => Some(Doubling::None),
            1 => Some(Doubling::Coinche),
            2 => Some(Doubling::Surcoinche),
            _ => None,
        }
    }
}

/// Le contrat d'une donne, pour le barème.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScoredContract {
    pub kind: ContractKind,
    /// Camp preneur (0 = N-S, 1 = E-O).
    pub team: u8,
    /// Siège du preneur : celui qui doit faire seul les huit plis d'une générale.
    pub declarer: u8,
    pub doubling: Doubling,
}

impl ScoredContract {
    /// Depuis le contrat du moteur : points 80–160, capot 250, ou générale (tes règles,
    /// GEN-01).
    ///
    /// # Panics
    /// Si `contract.coinche` n'est pas 0, 1 ou 2 — le barème historique s'arrêtait
    /// déjà sur ce cas (`unreachable!`).
    pub fn from_legacy(contract: &Contract, declarer: u8) -> ScoredContract {
        let kind = if contract.is_take() {
            ContractKind::Take
        } else if contract.is_generale() {
            ContractKind::Generale
        } else if contract.is_capot() {
            ContractKind::Capot(contract.point_value())
        } else {
            ContractKind::Points(contract.point_value())
        };
        let doubling = Doubling::from_level(contract.coinche)
            .unwrap_or_else(|| panic!("niveau de coinche invalide : {}", contract.coinche));
        ScoredContract {
            kind,
            team: contract.team,
            declarer,
            doubling,
        }
    }

    /// Le contrat d'un état : comme [`ScoredContract::from_legacy`], avec la valeur du
    /// capot portée par la politique d'enchères des règles de l'état (260 en contrée,
    /// BID-01). Le preneur est `last_bidder`.
    pub fn from_state(state: &GameState) -> ScoredContract {
        let mut c = ScoredContract::from_legacy(&state.contract, state.last_bidder);
        if let (ContractKind::Capot(_), Some(rules)) = (c.kind, state.ruleset.rules()) {
            // Des règles inconnues sont refusées par le barème (`InvalidRuleset`).
            c.kind = ContractKind::Capot(rules.bidding.capot_value());
        }
        c
    }
}

impl Doubling {
    /// Niveau de contre, tel que `Contract::coinche` le code.
    pub const fn level(self) -> u8 {
        match self {
            Doubling::None => 0,
            Doubling::Coinche => 1,
            Doubling::Surcoinche => 2,
        }
    }
}

/// Qui a fait les huit plis de la donne.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sweep {
    /// Les plis sont partagés entre les deux camps.
    None,
    /// Le camp a fait les huit plis (capot), et aucun joueur ne les a tous faits seul —
    /// ou la répartition par joueur n'est pas connue (solveur DD, état sans plis par
    /// joueur avant RUL-04).
    Team(u8),
    /// Le joueur a fait seul les huit plis (générale, annoncée ou non). Son camp a
    /// donc fait capot.
    Player(u8),
}

impl Sweep {
    /// Depuis le nombre de plis de chaque joueur.
    pub fn from_tricks_by_player(tricks: [u8; 4]) -> Sweep {
        if let Some(seat) = (0..4u8).find(|&s| tricks[s as usize] == 8) {
            return Sweep::Player(seat);
        }
        match (0..2u8).find(|&t| tricks[t as usize] + tricks[t as usize + 2] == 8) {
            Some(team) => Sweep::Team(team),
            None => Sweep::None,
        }
    }

    /// Le camp qui a fait capot, s'il y en a un.
    pub const fn team(self) -> Option<u8> {
        match self {
            Sweep::None => None,
            Sweep::Team(t) => Some(t),
            Sweep::Player(s) => Some(s % 2),
        }
    }
}

/// Résultat brut d'une donne : tout ce que le barème lit, rien de plus.
///
/// Les tableaux par camp sont indexés `[N-S, E-O]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DealOutcome {
    pub contract: ScoredContract,
    /// Points de plis par camp, **dix de der à 10** : somme 162 (P du §7). La prime
    /// d'un capot n'y est pas, elle se déduit de `sweep`.
    pub trick_points: [i16; 2],
    pub sweep: Sweep,
    /// Belotes par camp (B), en points.
    pub belote: [i16; 2],
    /// Annonces retenues après comparaison, par camp (A), en points.
    pub announcements: [i16; 2],
}

impl DealOutcome {
    /// Donne terminée d'un état du moteur.
    ///
    /// Le moteur compte le dix de der à 100 sur un capot (`state.points` à 252) ; la
    /// prime est retirée des points de plis et portée par `sweep`.
    ///
    /// Les annonces sont celles que l'état a retenues (`GameState::retained_announcements`).
    ///
    /// Le capot d'équipe vient de `tricks_won`. Il devient une générale
    /// (`Sweep::Player`) quand les gagnants mémorisés des plis (RUL-04) montrent qu'un
    /// joueur de ce camp les a tous faits — seulement si l'historique des huit plis est
    /// rempli : un état fabriqué à la main (`tricks_won` posé sans jouer) reste un
    /// capot d'équipe.
    pub fn from_state(state: &GameState) -> DealOutcome {
        let taker = state.contract.team as usize;
        let defense = 1 - taker;
        let team = if state.tricks_won[taker] == 8 {
            Some(taker as u8)
        } else if state.tricks_won[defense] == 8 {
            Some(defense as u8)
        } else {
            None
        };
        let played = state.trick_history.iter().all(|t| t.iter().all(|&c| c != crate::card::EMPTY));
        let sole = (0..4u8).find(|&s| state.tricks_by_player()[s as usize] == 8);
        let sweep = match (team, sole) {
            (None, _) => Sweep::None,
            (Some(t), Some(seat)) if played && seat % 2 == t => Sweep::Player(seat),
            (Some(t), _) => Sweep::Team(t),
        };
        let mut outcome = DealOutcome::from_engine_points(
            ScoredContract::from_state(state),
            [state.points[0] as i16, state.points[1] as i16],
            sweep,
            belote_bonus(state),
        );
        // Annonces retenues à la fin du premier pli (ANN-03, ANN-04) ; toujours nulles hors
        // profil à annonces.
        outcome.announcements = state.retained_announcements().points.map(|p| p as i16);
        outcome
    }

    /// Objectif d'une générale annoncée : le déclarant fait seul les huit plis (§3, T06).
    /// Un pli du partenaire la fait chuter, même si le camp fait capot. Sans objet pour un
    /// autre contrat : `false`.
    pub fn generale_made(&self) -> bool {
        self.contract.kind == ContractKind::Generale && self.sweep == Sweep::Player(self.contract.declarer)
    }

    /// Donne vue depuis un total N-S **final** en points cartes du moteur (dix de der
    /// à 100 sur capot) — ce que rend le solveur DD pour un monde.
    ///
    /// Le total de la donne vient de [`total_card_points`] ; un camp à 252 a fait
    /// capot. `belote` est la belote finale par camp (voir [`final_belote`]). Les annonces
    /// sont celles du monde (`announce::world_announcements`).
    pub fn from_ns_card_points(state: &GameState, ns_card_pts: i16, belote: [i16; 2]) -> DealOutcome {
        let total = total_card_points(state, ns_card_pts);
        let card = [ns_card_pts, total - ns_card_pts];
        let taker = state.contract.team as usize;
        let defense = 1 - taker;
        let sweep = if card[taker] == CAPOT_PTS {
            Sweep::Team(taker as u8)
        } else if card[defense] == CAPOT_PTS {
            Sweep::Team(defense as u8)
        } else {
            Sweep::None
        };
        let mut outcome = DealOutcome::from_engine_points(ScoredContract::from_state(state), card, sweep, belote);
        // Annonces de ce monde (ANN-05) : retenues, ou attribuées pendant le premier pli.
        outcome.announcements = crate::announce::world_announcements(state);
        outcome
    }

    /// Points du moteur (dix de der à 100 pour le camp qui a fait capot) ramenés à
    /// la convention de `trick_points`.
    fn from_engine_points(contract: ScoredContract, mut points: [i16; 2], sweep: Sweep, belote: [i16; 2]) -> DealOutcome {
        if let Some(team) = sweep.team() {
            points[team as usize] -= CAPOT_BONUS;
        }
        DealOutcome {
            contract,
            trick_points: points,
            sweep,
            belote,
            announcements: [0, 0],
        }
    }
}

/// Le score d'une donne, détaillé.
///
/// `credited` fait foi. Les autres champs disent d'où il vient ; ils ne s'additionnent
/// pas forcément (une politique peut multiplier une somme, ou créditer 162 points
/// fixes au lieu des points de plis réels).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScoreBreakdown {
    /// Points de plis par camp (P), dix de der à 10, tels que reçus.
    pub trick_points: [i16; 2],
    /// Qui a fait les huit plis : capot ou générale détectés, annoncés ou non.
    pub sweep: Sweep,
    /// Critère de réussite du contrat, distinct du score crédité.
    pub made: bool,
    /// Valeur du contrat (C).
    pub contract_value: i16,
    /// Facteur de contre appliqué (M).
    pub multiplier: i16,
    /// Prime de capot comptée, par camp.
    pub capot_bonus: [i16; 2],
    /// Belotes comptées, par camp, après attribution.
    pub belote: [i16; 2],
    /// Annonces comptées, par camp, après attribution.
    pub announcements: [i16; 2],
    /// Points crédités au score du match, par camp.
    pub credited: [i16; 2],
}

/// Refus de marquer une donne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScoringError {
    /// L'état désigne des règles inconnues (`GameState::ruleset`, octet brut).
    InvalidRuleset(u8),
    /// Politique déclarée mais pas encore implémentée.
    NotImplemented(ScoringPolicy),
    /// Élément du résultat que cette politique ne connaît pas.
    Unsupported { policy: ScoringPolicy, what: &'static str },
}

impl fmt::Display for ScoringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScoringError::InvalidRuleset(id) => write!(f, "game state has no valid ruleset (id {id})"),
            ScoringError::NotImplemented(policy) => write!(f, "scoring policy {policy:?} is not implemented yet"),
            ScoringError::Unsupported { policy, what } => {
                write!(f, "scoring policy {policy:?} does not support {what}")
            }
        }
    }
}

impl std::error::Error for ScoringError {}

/// Marque une donne selon une politique.
///
/// Sous tes règles, une donne annulée (sans contrat, `ContractKind::Points(0)`) ne marque
/// rien (§7.4). `upstream_legacy` la traitait déjà ainsi, dans son propre barème.
pub fn score_deal(policy: ScoringPolicy, outcome: &DealOutcome) -> Result<ScoreBreakdown, ScoringError> {
    if policy != ScoringPolicy::Legacy && outcome.contract.kind == ContractKind::Points(0) {
        return Ok(voided(outcome));
    }
    match policy {
        ScoringPolicy::Legacy => legacy_score(outcome),
        ScoringPolicy::Coinche => coinche_score(outcome),
        ScoringPolicy::Contree => contree_score(outcome),
        ScoringPolicy::Classic => classic_score(outcome),
    }
}

/// Donne annulée : rien de crédité, aucun contrat.
fn voided(o: &DealOutcome) -> ScoreBreakdown {
    ScoreBreakdown {
        trick_points: o.trick_points,
        sweep: o.sweep,
        made: false,
        contract_value: 0,
        multiplier: 1,
        capot_bonus: [0, 0],
        belote: [0, 0],
        announcements: [0, 0],
        credited: [0, 0],
    }
}

/// Politique de score des règles de l'état.
#[inline]
pub fn scoring_policy(state: &GameState) -> Result<ScoringPolicy, ScoringError> {
    state
        .ruleset
        .rules()
        .map(|r| r.scoring)
        .ok_or(ScoringError::InvalidRuleset(state.ruleset.as_u8()))
}

/// Score détaillé d'une donne terminée, selon les règles de l'état.
pub fn deal_breakdown(state: &GameState) -> Result<ScoreBreakdown, ScoringError> {
    score_deal(scoring_policy(state)?, &DealOutcome::from_state(state))
}

/// [`score_deal`] sous la politique de l'état. Un état produit par le moteur a
/// toujours un barème : `Ruleset::new` refuse les profils non implémentés.
#[inline]
fn score_for_state(state: &GameState, outcome: &DealOutcome) -> ScoreBreakdown {
    scoring_policy(state)
        .and_then(|policy| score_deal(policy, outcome))
        .unwrap_or_else(|e| panic!("barème indisponible : {e}"))
}

/// Barème `upstream_legacy` : le module en tête de fichier, inchangé depuis le
/// 2026-07-31. Il compte en points cartes du moteur — 252 pour le camp qui a fait
/// capot — d'où la prime remise ici sur `trick_points`.
fn legacy_score(o: &DealOutcome) -> Result<ScoreBreakdown, ScoringError> {
    let unsupported = |what| {
        Err(ScoringError::Unsupported {
            policy: ScoringPolicy::Legacy,
            what,
        })
    };
    let c = o.contract;
    let (contract_value, is_capot_contract) = match c.kind {
        ContractKind::Points(v) => (v as i16, false),
        ContractKind::Capot(250) => (250, true),
        ContractKind::Capot(_) => return unsupported("this capot value"),
        ContractKind::Generale => return unsupported("generale contracts"),
        ContractKind::Take => return unsupported("take contracts"),
    };
    if o.announcements != [0, 0] {
        return unsupported("announcements");
    }
    // ×1, ×2, ×3 : les multiplicateurs de la politique d'enchères historique.
    let mult = crate::ruleset::BiddingPolicy::Legacy
        .multiplier(c.doubling.level())
        .expect("trois niveaux de contre sous upstream_legacy");

    let taker = c.team as usize;
    let defense = 1 - taker;
    let sweep_team = o.sweep.team();
    let card = |t: usize| o.trick_points[t] + if sweep_team == Some(t as u8) { CAPOT_BONUS } else { 0 };
    let (taker_pts, defense_pts) = (card(taker), card(defense));
    let capot_realise = sweep_team == Some(c.team);
    let belote = o.belote;
    let total_belote = belote[0] + belote[1];

    // Réussite : 8 plis pour un capot annoncé, sinon points + belote du preneur ≥ contrat.
    let made = if is_capot_contract {
        capot_realise
    } else {
        taker_pts + belote[taker] >= contract_value
    };

    let mut credited = [0i16; 2];
    let mut belote_counted = [0i16; 2];
    let mut capot_bonus = [0i16; 2];
    if made {
        if capot_realise {
            capot_bonus[taker] = CAPOT_BONUS;
        }
        if mult == 1 {
            // Preneurs : leurs points + contrat + leur belote. Défense : ses points et sa
            // belote — seulement sa belote sous un capot annoncé, où elle n'a aucun pli.
            credited[taker] = taker_pts + contract_value + belote[taker];
            credited[defense] = if is_capot_contract { 0 } else { defense_pts } + belote[defense];
            belote_counted = belote;
        } else {
            // Contré ou surcontré réussi : tous les points cartes de la donne (252 si le
            // preneur a fait les 8 plis, même sans capot annoncé) + contrat × mult + toute
            // la belote. Défense : rien.
            let base = if capot_realise { CAPOT_PTS } else { TOTAL_PTS };
            credited[taker] = base + contract_value * mult + total_belote;
            belote_counted[taker] = total_belote;
        }
    } else {
        // Chute : la défense prend les 162 points et le contrat × mult, plus toute la
        // belote, quel que soit le partage réel des plis.
        credited[defense] = TOTAL_PTS + contract_value * mult + total_belote;
        belote_counted[defense] = total_belote;
    }

    Ok(ScoreBreakdown {
        trick_points: o.trick_points,
        sweep: o.sweep,
        made,
        contract_value,
        multiplier: mult,
        capot_bonus,
        belote: belote_counted,
        announcements: [0, 0],
        credited,
    })
}

/// Barème de la coinche de tes règles (`house-rules.md` §7.1, ARB-05 ; ticket SCO-01).
///
/// - Réussite d'un contrat en points : `P_T ≥ 82` **et** `P_T + A_T + B_T ≥ C` ; d'un
///   capot : les huit plis au camp preneur. 81/81 est donc toujours une chute.
/// - Réussite ordinaire : `T = P_T + C + A_T + B_T`, `D = P_D + A_D + B_D`.
/// - Réussite coinchée ou surcoinchée : `T = M × (P_T + C + A_T + B_T)`, `D = B_D`
///   (ARB-05 a : les annonces de la défense sont perdues).
/// - Chute : `T = B_T` (annonces du preneur perdues, belote protégée) ;
///   `D = M × (162 + C + A_D + B_D + prime)`, prime = 90 si la défense a fait capot
///   (ARB-05 b et c : prime et belote de la défense dans l'assiette multipliée).
/// - Les huit plis du preneur valent 162 : aucune prime de capot pour lui, et un
///   capot ou une générale non annoncés ne changent pas le contrat.
///
/// La générale annoncée a son propre barème : [`coinche_generale_score`].
fn coinche_score(o: &DealOutcome) -> Result<ScoreBreakdown, ScoringError> {
    let unsupported = |what| {
        Err(ScoringError::Unsupported {
            policy: ScoringPolicy::Coinche,
            what,
        })
    };
    let c = o.contract;
    let (contract_value, is_capot_contract) = match c.kind {
        ContractKind::Points(v) => (v as i16, false),
        ContractKind::Capot(250) => (250, true),
        ContractKind::Capot(_) => return unsupported("this capot value"),
        ContractKind::Generale => return coinche_generale_score(o),
        ContractKind::Take => return unsupported("take contracts"),
    };
    let mult = crate::ruleset::BiddingPolicy::Coinche
        .multiplier(c.doubling.level())
        .expect("trois niveaux de contre en coinche");

    let taker = c.team as usize;
    let defense = 1 - taker;
    let [p, a, b] = [o.trick_points, o.announcements, o.belote];
    let sweep_team = o.sweep.team();

    let made = if is_capot_contract {
        sweep_team == Some(c.team)
    } else {
        p[taker] >= 82 && p[taker] + a[taker] + b[taker] >= contract_value
    };

    let mut credited = [0i16; 2];
    let mut announcements = [0i16; 2];
    let mut capot_bonus = [0i16; 2];
    if made {
        credited[taker] = mult * (p[taker] + contract_value + a[taker] + b[taker]);
        announcements[taker] = a[taker];
        if mult == 1 {
            credited[defense] = p[defense] + a[defense] + b[defense];
            announcements[defense] = a[defense];
        } else {
            credited[defense] = b[defense];
        }
    } else {
        if sweep_team == Some(defense as u8) {
            capot_bonus[defense] = CAPOT_BONUS;
        }
        credited[taker] = b[taker];
        credited[defense] = mult * (TOTAL_PTS + contract_value + a[defense] + b[defense] + capot_bonus[defense]);
        announcements[defense] = a[defense];
    }

    Ok(ScoreBreakdown {
        trick_points: p,
        sweep: o.sweep,
        made,
        contract_value,
        multiplier: mult,
        capot_bonus,
        // La belote est toujours gardée par son camp (§6).
        belote: b,
        announcements,
        credited,
    })
}

/// Belotes complètes (rebelote posée) par camp, 20 chacune : 0 ou 20 à l'atout
/// couleur, jusqu'à 80 en TA (une par couleur, TRU-03), 0 en SA.
fn belote_bonus(state: &GameState) -> [i16; 2] {
    let mut bonus = [0i16; 2];
    if state.contract.trump == TRUMP_ALL {
        for suit in 0..4 {
            if let (2, seat) = state.belote_in_suit(suit) {
                bonus[(seat % 2) as usize] += 20;
            }
        }
        return bonus;
    }
    for team in 0..2 {
        if state.belote[team] == 2 {
            bonus[team] = 20;
        }
    }
    bonus
}

/// Valeur d'une générale annoncée (C, ARB-07).
pub const GENERALE_CONTRACT_VALUE: i16 = 500;

/// Générale annoncée en coinche (ARB-07, GEN-02).
///
/// - Réussite : le déclarant fait seul les huit plis ([`DealOutcome::generale_made`]).
///   Un pli du partenaire la fait chuter, même si le camp fait capot.
/// - Réussie : `T = 162 + 500 + A_T + B_T` (662 hors bonus) ; `D = A_D + B_D`, la
///   défense n'ayant aucun pli (formule ordinaire du §7.1 avec M = 1).
/// - Chutée : `T = B_T` ; `D = 162 + 500 + A_D + B_D`.
/// - Multiplicateur toujours 1 : une générale coinchée n'existe pas (ARB-10) et est
///   refusée. Aucune autre prime, pas même celle d'un capot de la défense (ARB-07).
fn coinche_generale_score(o: &DealOutcome) -> Result<ScoreBreakdown, ScoringError> {
    let c = o.contract;
    if c.doubling != Doubling::None {
        return Err(ScoringError::Unsupported {
            policy: ScoringPolicy::Coinche,
            what: "doubled generale contracts (ARB-10)",
        });
    }
    let taker = c.team as usize;
    let defense = 1 - taker;
    let [p, a, b] = [o.trick_points, o.announcements, o.belote];
    let made = o.generale_made();
    let mut credited = [0i16; 2];
    let mut announcements = [0i16; 2];
    if made {
        credited[taker] = TOTAL_PTS + GENERALE_CONTRACT_VALUE + a[taker] + b[taker];
        credited[defense] = p[defense] + a[defense] + b[defense];
        announcements = a;
    } else {
        credited[taker] = b[taker];
        credited[defense] = TOTAL_PTS + GENERALE_CONTRACT_VALUE + a[defense] + b[defense];
        announcements[defense] = a[defense];
    }
    Ok(ScoreBreakdown {
        trick_points: p,
        sweep: o.sweep,
        made,
        contract_value: GENERALE_CONTRACT_VALUE,
        multiplier: 1,
        capot_bonus: [0, 0],
        belote: b,
        announcements,
        credited,
    })
}

/// Prime du dernier pli en contrée quand le camp preneur fait les huit plis
/// (ARB-06) : 100 au lieu de 10 sur un capot, 350 sur une générale.
const CONTREE_GENERALE_BONUS: i16 = 350 - 10;

/// Barème de la contrée de tes règles (`house-rules.md` §7.2, ARB-06, ARB-16 ;
/// ticket CON-01). Ni annonces ni TA/SA dans ce profil.
///
/// - Points de plis du preneur : `P_T`, augmentés de la prime du dernier pli si son
///   camp fait les huit plis, annoncés ou non : 252 sur un capot, 502 sur une
///   générale (huit plis d'un même joueur du camp). Jamais de prime pour la défense.
/// - Réussite d'un contrat en points : `P_T + B_T ≥ C`, sauf litige 81/81 (chute) ;
///   d'un capot (260) : les huit plis au camp ; d'une générale : les huit plis au
///   seul déclarant.
/// - Réussite : `T = P_T + B_T` sans contre, `T = P_T + M × C + B_T` contrée ou
///   surcontrée ; `D = P_D + B_D` sans contre, `D = B_D` sinon.
/// - Chute : `T = B_T` ; `D = 162 + B_D` sans contre, `D = 162 + M × C + B_D` sinon.
/// - La générale ne se contre pas (ARB-10) : `M = 1`, d'où 502 + B_T en réussite et
///   162 + B_D en chute (ARB-16).
fn contree_score(o: &DealOutcome) -> Result<ScoreBreakdown, ScoringError> {
    let unsupported = |what| {
        Err(ScoringError::Unsupported {
            policy: ScoringPolicy::Contree,
            what,
        })
    };
    let c = o.contract;
    let contract_value = match c.kind {
        ContractKind::Points(v) => v as i16,
        ContractKind::Capot(260) => 260,
        ContractKind::Capot(_) => return unsupported("this capot value"),
        ContractKind::Generale if c.doubling != Doubling::None => {
            return unsupported("doubled generale contracts (ARB-10)");
        }
        ContractKind::Generale => GENERALE_CONTRACT_VALUE,
        ContractKind::Take => return unsupported("take contracts"),
    };
    if o.announcements != [0, 0] {
        return unsupported("announcements");
    }
    let mult = crate::ruleset::BiddingPolicy::Contree
        .multiplier(c.doubling.level())
        .expect("trois niveaux de contre en contrée");

    let taker = c.team as usize;
    let defense = 1 - taker;
    let [p, b] = [o.trick_points, o.belote];
    let mut capot_bonus = [0i16; 2];
    match o.sweep {
        Sweep::Player(seat) if (seat % 2) as usize == taker => capot_bonus[taker] = CONTREE_GENERALE_BONUS,
        Sweep::Team(team) if team as usize == taker => capot_bonus[taker] = CAPOT_BONUS,
        _ => {}
    }
    let taker_pts = p[taker] + capot_bonus[taker];

    let made = match c.kind {
        ContractKind::Capot(_) => o.sweep.team() == Some(c.team),
        ContractKind::Generale => o.generale_made(),
        _ => p != [81, 81] && taker_pts + b[taker] >= contract_value,
    };

    let mut credited = [0i16; 2];
    if made {
        credited[taker] = taker_pts + b[taker] + if mult > 1 { mult * contract_value } else { 0 };
        credited[defense] = if mult == 1 { p[defense] + b[defense] } else { b[defense] };
    } else {
        capot_bonus = [0, 0];
        credited[taker] = b[taker];
        credited[defense] = TOTAL_PTS + b[defense] + if mult > 1 { mult * contract_value } else { 0 };
    }

    Ok(ScoreBreakdown {
        trick_points: p,
        sweep: o.sweep,
        made,
        contract_value,
        multiplier: mult,
        capot_bonus,
        belote: b,
        announcements: [0, 0],
        credited,
    })
}

/// Barème de la belote classique de tes règles (`house-rules.md` §7.3, ARB-08 ; ticket
/// CLA-02), avec ou sans annonces.
///
/// - Réussite : `P_T ≥ 82`, toujours. Ni la belote ni les annonces ne comptent pour
///   l'atteindre ; 81/81 est une chute, sans report.
/// - Réussite : `T = P_T + B_T + A_T + prime`, `D = P_D + B_D + A_D`, prime = 90 si le camp
///   preneur fait les huit plis (capot à 252). Aucun contrat ajouté.
/// - Chute : `T = B_T` (annonces du preneur perdues, pas transférées : ARB-08) ;
///   `D = 162 + B_D + A_D + prime`, prime = 90 si la défense fait les huit plis.
/// - Pas de générale en classique (ARB-08) : les huit plis d'un seul joueur sont un capot.
fn classic_score(o: &DealOutcome) -> Result<ScoreBreakdown, ScoringError> {
    let unsupported = |what| {
        Err(ScoringError::Unsupported {
            policy: ScoringPolicy::Classic,
            what,
        })
    };
    let c = o.contract;
    if c.kind != ContractKind::Take {
        return unsupported("contracts other than a take");
    }
    if c.doubling != Doubling::None {
        return unsupported("doubled contracts");
    }
    let taker = c.team as usize;
    let defense = 1 - taker;
    let [p, a, b] = [o.trick_points, o.announcements, o.belote];
    let made = p[taker] >= 82;
    let mut capot_bonus = [0i16; 2];
    let mut announcements = [0i16; 2];
    let mut credited = [0i16; 2];
    if made {
        if o.sweep.team() == Some(c.team) {
            capot_bonus[taker] = CAPOT_BONUS;
        }
        credited[taker] = p[taker] + b[taker] + a[taker] + capot_bonus[taker];
        credited[defense] = p[defense] + b[defense] + a[defense];
        announcements = a;
    } else {
        if o.sweep.team() == Some(defense as u8) {
            capot_bonus[defense] = CAPOT_BONUS;
        }
        credited[taker] = b[taker];
        credited[defense] = TOTAL_PTS + b[defense] + a[defense] + capot_bonus[defense];
        announcements[defense] = a[defense];
    }
    Ok(ScoreBreakdown {
        trick_points: p,
        sweep: o.sweep,
        made,
        contract_value: 0,
        multiplier: 1,
        capot_bonus,
        belote: b,
        announcements,
        credited,
    })
}

/// Score d'une donne terminée, selon les règles de l'état.
///
/// # Panics
/// Si l'état désigne des règles sans barème implémenté (voir [`deal_breakdown`],
/// qui rend l'erreur).
pub fn compute_deal_score(state: &GameState) -> DealScore {
    DealScore {
        scores: score_for_state(state, &DealOutcome::from_state(state)).credited,
    }
}

/// Le barème `upstream_legacy`, à partir des seuls points cartes — sans état terminal.
///
/// Les pages d'analyse et `bench_match_equity` s'en servent ; IS-DD passe désormais
/// par [`deal_score_delta_with_belote`], qui suit le profil du monde. Le solveur DD
/// rend des **points cartes** par carte et par monde, or ce ne sont pas eux qui
/// décident une donne. L'écart entre les deux est une marche de `4V` au seuil du
/// contrat, et une pente nulle en dessous — voir [docs/classement_et_scoring.md].
///
/// `card_pts` : [N-S, E-O], de somme 162 (ou 252 sur capot réalisé).
/// `capot_realise` : le preneur a fait les 8 plis.
pub fn deal_score_from_card_points(
    contract: &Contract,
    card_pts: [i16; 2],
    belote: [i16; 2],
    capot_realise: bool,
) -> DealScore {
    let sweep = if capot_realise {
        Sweep::Team(contract.team)
    } else {
        Sweep::None
    };
    // Le siège du preneur n'est pas connu ici ; le barème legacy ne le lit pas.
    let outcome = DealOutcome::from_engine_points(
        ScoredContract::from_legacy(contract, contract.team),
        card_pts,
        sweep,
        belote,
    );
    let s = score_deal(ScoringPolicy::Legacy, &outcome).expect("contrat upstream_legacy, sans annonces");
    DealScore { scores: s.credited }
}

// ── Du solveur DD au barème ──
//
// Le solveur rend des **points cartes**, et ce ne sont pas eux qui décident une
// donne : l'écart entre les deux est une marche de `4V` au seuil du contrat et
// une pente nulle en dessous. Toute lecture d'une valeur DD comme « ce que ce
// coup rapporte » doit donc passer par ici.
//
// Ces trois fonctions vivaient en privé dans `is_dd.rs`, seul appelant jusqu'au
// 2026-08-05 ; les pages d'analyse en ont besoin aussi, et le barème n'a le
// droit d'exister qu'une fois.

/// Total des points cartes de la donne, dix de der compris, connaissant le
/// total N-S final.
///
/// 162 normalement, 252 quand un camp fait capot (le dix de der y vaut 100).
///
/// **Une seule situation reste ambiguë** : `ns == 0` peut vouloir dire « E-O a
/// fait capot » (252) ou « N-S n'a ramassé que des plis à zéro point » (162) —
/// il y a 11 cartes sans valeur dans un jeu, donc le second cas existe. Les
/// plis déjà joués tranchent la plupart du temps : si N-S en a gagné un, le
/// capot est impossible. Sinon on retient le capot, de loin le plus fréquent
/// quand un camp finit à zéro. L'erreur résiduelle vaut 90 points de score sur
/// un écart qui en fait plusieurs centaines, et seulement dans ce cas-là.
#[inline]
pub fn total_card_points(state: &GameState, ns_card_pts: i16) -> i16 {
    if ns_card_pts == CAPOT_PTS {
        return CAPOT_PTS; // N-S a tout pris : sans ambiguïté
    }
    if ns_card_pts == 0 && state.tricks_won[0] == 0 {
        return CAPOT_PTS;
    }
    TOTAL_PTS
}

/// Belote/rebelote **finale**, par camp, depuis une donne en cours.
///
/// [`compute_deal_score`] lit `state.belote`, qui ne compte que ce qui a **déjà
/// été joué** (`check_belote` dans `apply_play`) et sous-estime donc en cours de
/// donne. Ici on veut la belote finale : elle est acquise dès qu'un joueur
/// détient Dame **et** Roi d'atout, puisqu'il finira forcément par jouer les
/// deux — d'où `hands | played_by`, les mains initiales reconstituées.
///
/// `trump` est celui du contrat : une couleur (0-3), [`TRUMP_ALL`] (une belote par
/// couleur, TRU-03) ou [`TRUMP_NONE`] (aucune).
#[inline]
pub fn final_belote(
    hands: &[crate::card::CardSet; 4],
    played_by: &[crate::card::CardSet; 4],
    trump: u8,
) -> [i16; 2] {
    let suits = match trump {
        TRUMP_ALL => 0..4,
        TRUMP_NONE => 0..0,
        suit => suit..suit + 1,
    };
    let mut bonus = [0i16; 2];
    for suit in suits {
        // Bits de rang : Dame = 4, Roi = 5 ; indice de carte = couleur × 8 + rang.
        let mask = (1u32 << (suit * 8 + 4)) | (1u32 << (suit * 8 + 5));
        for p in 0..4usize {
            if (hands[p] | played_by[p]) & mask == mask {
                bonus[p % 2] += 20;
            }
        }
    }
    bonus
}

/// Écart de score marqué **N-S − E-O** correspondant à un total N-S en points
/// cartes — typiquement une valeur rendue par le solveur DD.
///
/// C'est la conversion complète : réussite ou chute, valeur du contrat,
/// contré/surcontré, capot, dix de der, belote. Le résultat est signé et vit sur
/// une échelle de ±500 (davantage sous coinche), sans rapport avec les 0-252 des
/// points cartes — **les deux ne se soustraient pas**.
///
/// `played_by[seat]` = les cartes que ce siège a déjà posées, nécessaires pour
/// reconstituer la belote finale.
///
/// Le barème est celui du profil de l'état (`GameState::ruleset`).
#[inline]
pub fn deal_score_delta(
    state: &GameState,
    played_by: &[crate::card::CardSet; 4],
    ns_card_pts: i16,
) -> i16 {
    let belote = final_belote(&state.hands, played_by, state.contract.trump);
    deal_score_delta_with_belote(state, ns_card_pts, belote)
}

/// [`deal_score_delta`] quand la belote finale par camp est déjà connue — c'est le
/// cas d'IS-DD, qui la calcule une fois par monde.
#[inline]
pub fn deal_score_delta_with_belote(state: &GameState, ns_card_pts: i16, belote: [i16; 2]) -> i16 {
    let s = score_for_state(state, &DealOutcome::from_ns_card_points(state, ns_card_pts, belote));
    s.credited[0] - s.credited[1]
}

/// Écart de score N-S − E-O d'une générale (GEN-03), réussie ou chutée : ce que
/// rend une recherche booléenne (`generale::generale_root_scores`) ramené au barème
/// du profil de l'état. Les points de plis n'y comptent pas, hors ceux de la défense
/// sur une générale réussie, qui sont nuls (le déclarant a tous les plis).
///
/// # Panics
/// Si l'état ne joue pas une générale, ou si son profil ne la marque pas.
pub fn generale_score_delta_with_belote(state: &GameState, made: bool, belote: [i16; 2]) -> i16 {
    assert!(state.contract.is_generale(), "l'état joue une générale");
    let taker = state.contract.team as usize;
    let mut trick_points = [0i16; 2];
    trick_points[if made { taker } else { 1 - taker }] = TOTAL_PTS;
    let outcome = DealOutcome {
        contract: ScoredContract::from_state(state),
        trick_points,
        sweep: if made { Sweep::Player(state.last_bidder) } else { Sweep::None },
        belote,
        announcements: crate::announce::world_announcements(state),
    };
    let s = score_for_state(state, &outcome);
    debug_assert_eq!(s.made, made);
    s.credited[0] - s.credited[1]
}

/// Le contrat est-il tenu, pour un total N-S en points cartes donné ?
///
/// C'est le seul prédicat qui sépare les deux régimes du barème, donc **le seul
/// qui distingue une erreur qui coûte des points d'une erreur qui renverse la
/// donne**. Il ne se déduit pas de l'écart rendu par [`deal_score_delta`] : un
/// écart négatif peut aussi bien être une chute du preneur N-S qu'un contrat
/// tenu par E-O.
///
/// La belote compte : `scoring` l'ajoute au total du preneur pour décider de la
/// réussite, donc elle **déplace le seuil** au lieu d'ajouter 20 points au bout.
///
/// C'est le critère `made` du [`ScoreBreakdown`], sous le barème du profil de l'état.
#[inline]
pub fn contract_made(
    state: &GameState,
    played_by: &[crate::card::CardSet; 4],
    ns_card_pts: i16,
) -> bool {
    let belote = final_belote(&state.hands, played_by, state.contract.trump);
    score_for_state(state, &DealOutcome::from_ns_card_points(state, ns_card_pts, belote)).made
}

/// La **marche** du barème : le plus grand saut de [`deal_score_delta`] entre
/// deux totaux de points cartes voisins.
///
/// [`deal_score_delta`] est une fonction en escalier des points cartes — plate
/// sous le seuil du contrat, de pente 2 au-dessus dans un contrat normal tenu,
/// et **plate des deux côtés sous contré**, où seul compte tenu/chuté. Sa marche
/// est donc l'unité dans laquelle un écart de score de donne se lit : `4V` sur
/// un contrat normal, `2(162 + V·mult)` sous coinche. Un écart bien plus petit
/// qu'elle ne dit rien de l'issue de la donne.
///
/// **À quoi ça sert** : comparer un écart de score de donne à un seuil absolu
/// n'a pas de sens, la même valeur ne pesant pas pareil selon le contrat. Un
/// seuil s'exprime en fraction de cette marche. C'est ce que fait la grille
/// erreur / malchance / coup heureux de Rejouer, dont le seuil valait 1,0 point
/// pour tous les contrats — trois à neuf fois plus fin que ce qu'un seul monde
/// IS-DD peut déplacer sous contré.
///
/// **Deux réserves.** (1) Le saut à la frontière du capot (`ns == 0`) dépend de
/// `state.tricks_won[0]`, seule ambiguïté que [`total_card_points`] documente :
/// la valeur rendue peut donc changer en cours de donne pour un capot annoncé
/// par E-O. L'appelant qui veut une constante de donne l'évalue à la première
/// décision, avant qu'aucun pli ne soit ramassé. (2) Elle vaut 0 sur un capot
/// déjà chuté, où le barème est effectivement constant : plus aucune carte ne
/// change le score, ce qui est une réponse et pas une panne.
pub fn deal_score_step(state: &GameState, played_by: &[crate::card::CardSet; 4]) -> i16 {
    if state.contract.value == 0 {
        return 0;
    }
    let mut step = 0i16;
    let mut prev = deal_score_delta(state, played_by, 0);
    for ns in 1..=CAPOT_PTS {
        let cur = deal_score_delta(state, played_by, ns);
        step = step.max((cur - prev).abs());
        prev = cur;
    }
    step
}

/// Convert deal score to rewards for RL: team 0 gets positive/negative based on comparison.
pub fn deal_rewards(state: &GameState) -> [f32; 2] {
    if state.contract.value == 0 {
        // No contract was made (4 passes) → no points
        return [0.0, 0.0];
    }
    let score = compute_deal_score(state);
    // Simple reward: normalized score difference
    [score.scores[0] as f32, score.scores[1] as f32]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_scored_state(
        taker_team: u8,
        bid_value: u8,
        trump: u8,
        coinche: u8,
        taker_pts: u8,
        defense_pts: u8,
        taker_tricks: u8,
        taker_belote: u8,
        defense_belote: u8,
    ) -> GameState {
        let hands = [0; 4]; // empty hands (done)
        let mut state = GameState::new(0, hands);
        state.phase = Phase::Done;
        state.contract = Contract {
            trump,
            value: bid_value,
            team: taker_team,
            coinche,
        };
        let defense = 1 - taker_team;
        state.points[taker_team as usize] = taker_pts;
        state.points[defense as usize] = defense_pts;
        state.tricks_won[taker_team as usize] = taker_tricks;
        state.tricks_won[defense as usize] = 8 - taker_tricks;
        state.belote[taker_team as usize] = taker_belote;
        state.belote[defense as usize] = defense_belote;
        state
    }

    /// Un état de jeu nu, sans plis joués : ce qu'il faut à `deal_score_delta`.
    fn make_playing_state(taker_team: u8, bid_value: u8, trump: u8, coinche: u8) -> GameState {
        let mut state = GameState::new(0, [0; 4]);
        state.phase = Phase::Playing;
        state.contract = Contract {
            trump,
            value: bid_value,
            team: taker_team,
            coinche,
        };
        state
    }

    /// Le barème tel qu'il était avant RUL-02, **figé** : référence de non-régression
    /// de la politique `upstream_legacy`, et rien d'autre. Ne pas l'appeler hors test.
    fn frozen_legacy(contract: &Contract, card_pts: [i16; 2], belote: [i16; 2], capot_realise: bool) -> [i16; 2] {
        let taker = contract.team as usize;
        let defense = 1 - taker;
        let total_belote = belote[0] + belote[1];
        let v = contract.point_value() as i16;
        let mult = [1i16, 2, 3][contract.coinche as usize];
        let mut s = [0i16; 2];
        let reussi = if contract.is_capot() {
            capot_realise
        } else {
            card_pts[taker] + belote[taker] >= v
        };
        if !reussi {
            s[defense] = TOTAL_PTS + v * mult + total_belote;
        } else if mult > 1 {
            let base = if capot_realise { CAPOT_PTS } else { TOTAL_PTS };
            s[taker] = base + v * mult + total_belote;
        } else if contract.is_capot() {
            s[taker] = card_pts[taker] + v + belote[taker];
            s[defense] = belote[defense];
        } else {
            s[taker] = card_pts[taker] + v + belote[taker];
            s[defense] = card_pts[defense] + belote[defense];
        }
        s
    }

    /// Tous les contrats, camps, contres, belotes, et tous les totaux N-S de 0 à 252 :
    /// la politique `upstream_legacy` rend exactement l'ancien barème, par les trois
    /// portes d'entrée (points cartes, valeur DD, état terminal).
    #[test]
    fn legacy_policy_is_the_frozen_barème_everywhere() {
        let mut checked = 0;
        for value in [0u8, 8, 9, 10, 11, 12, 13, 14, 15, 16, 25] {
            for team in 0..2u8 {
                for coinche in 0..3u8 {
                    let contract = Contract { trump: 2, value, team, coinche };
                    for belote in [[0, 0], [20, 0], [0, 20], [20, 20]] {
                        for ns in 0..=CAPOT_PTS {
                            for total in [TOTAL_PTS, CAPOT_PTS] {
                                if ns > total {
                                    continue;
                                }
                                let card = [ns, total - ns];
                                for capot in [false, true] {
                                    assert_eq!(
                                        deal_score_from_card_points(&contract, card, belote, capot).scores,
                                        frozen_legacy(&contract, card, belote, capot),
                                        "{contract:?} {card:?} {belote:?} capot={capot}"
                                    );
                                }
                            }
                            // Valeur DD : même conversion que l'ancien `deal_score_delta`.
                            let mut state = make_playing_state(team, value, 2, coinche);
                            for tricks in [0u8, 1] {
                                state.tricks_won = [tricks, 0];
                                let total = total_card_points(&state, ns);
                                if ns > total {
                                    continue;
                                }
                                let card = [ns, total - ns];
                                let old = frozen_legacy(&contract, card, belote, card[team as usize] == CAPOT_PTS);
                                assert_eq!(deal_score_delta_with_belote(&state, ns, belote), old[0] - old[1]);
                                let made = DealOutcome::from_ns_card_points(&state, ns, belote);
                                let made = score_deal(ScoringPolicy::Legacy, &made).unwrap().made;
                                let old_made = if contract.is_capot() {
                                    card[team as usize] == CAPOT_PTS
                                } else {
                                    card[team as usize] + belote[team as usize] >= contract.point_value() as i16
                                };
                                assert_eq!(made, old_made, "{contract:?} ns={ns}");
                                checked += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 50_000, "{checked}");

        // État terminal : points du moteur et plis, y compris incohérents entre eux.
        for value in [8u8, 10, 16, 25] {
            for team in 0..2u8 {
                for coinche in 0..3u8 {
                    for (pts, tricks) in [(0u8, 0u8), (81, 4), (100, 5), (162, 7), (162, 8), (252, 8), (252, 7)] {
                        for (tb, db) in [(0u8, 0u8), (2, 0), (0, 2), (1, 2)] {
                            let other = if pts == 252 { 0 } else { 162 - pts };
                            let state = make_scored_state(team, value, 2, coinche, pts, other, tricks, tb, db);
                            let taker = team as usize;
                            let card = [state.points[0] as i16, state.points[1] as i16];
                            let old = frozen_legacy(&state.contract, card, belote_bonus(&state), state.tricks_won[taker] == 8);
                            assert_eq!(compute_deal_score(&state).scores, old, "{:?} {pts} {tricks}", state.contract);
                            assert_eq!(deal_breakdown(&state).unwrap().credited, old);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn breakdown_explains_the_legacy_score() {
        // 100 par N-S, 88 points + belote : réussi grâce à la belote.
        let state = make_scored_state(0, 10, 1, 0, 88, 74, 4, 2, 0);
        let b = deal_breakdown(&state).unwrap();
        assert_eq!(
            b,
            ScoreBreakdown {
                trick_points: [88, 74],
                sweep: Sweep::None,
                made: true,
                contract_value: 100,
                multiplier: 1,
                capot_bonus: [0, 0],
                belote: [20, 0],
                announcements: [0, 0],
                credited: [208, 74],
            }
        );
        // Capot annoncé et contré par E-O : prime de capot, toute la belote au preneur.
        let state = make_scored_state(1, 25, 0, 1, 252, 0, 8, 2, 2);
        let b = deal_breakdown(&state).unwrap();
        assert_eq!(b.trick_points, [0, 162], "dix de der ramené à 10");
        assert_eq!(b.sweep, Sweep::Team(1));
        assert!(b.made);
        assert_eq!((b.contract_value, b.multiplier), (250, 2));
        assert_eq!(b.capot_bonus, [0, 90]);
        assert_eq!(b.belote, [0, 40]);
        assert_eq!(b.credited, [0, 252 + 500 + 40]);
        // Chute : toute la belote à la défense, pas de prime pour son capot.
        let state = make_scored_state(0, 10, 0, 0, 0, 252, 0, 2, 0);
        let b = deal_breakdown(&state).unwrap();
        assert!(!b.made);
        assert_eq!(b.sweep, Sweep::Team(1));
        assert_eq!((b.capot_bonus, b.belote, b.credited), ([0, 0], [0, 20], [0, 282]));
    }

    /// Un état fabriqué sans jouer (`tricks_won` posé, comme dans `bid_train_env`)
    /// n'a pas d'historique : son capot reste un capot d'équipe, quoi que disent les
    /// gagnants de plis restés à zéro (Nord).
    #[test]
    fn a_hand_built_state_keeps_a_team_capot() {
        let state = make_scored_state(0, 10, 1, 0, 252, 0, 8, 0, 0);
        assert_eq!(state.tricks_by_player(), [8, 0, 0, 0], "gagnants à zéro = Nord");
        assert_eq!(DealOutcome::from_state(&state).sweep, Sweep::Team(0));
        let state = make_scored_state(1, 10, 1, 0, 252, 0, 8, 0, 0);
        assert_eq!(DealOutcome::from_state(&state).sweep, Sweep::Team(1));
    }

    // ── SCO-01 : score de la coinche sous tes règles ──

    fn coinche(kind: ContractKind, team: u8, doubling: Doubling, p: [i16; 2], sweep: Sweep, b: [i16; 2], a: [i16; 2]) -> ScoreBreakdown {
        let outcome = DealOutcome {
            contract: ScoredContract { kind, team, declarer: team, doubling },
            trick_points: p,
            sweep,
            belote: b,
            announcements: a,
        };
        score_deal(ScoringPolicy::Coinche, &outcome).unwrap()
    }

    fn contree(kind: ContractKind, declarer: u8, doubling: Doubling, p: [i16; 2], sweep: Sweep, b: [i16; 2]) -> ScoreBreakdown {
        let outcome = DealOutcome {
            contract: ScoredContract { kind, team: declarer % 2, declarer, doubling },
            trick_points: p,
            sweep,
            belote: b,
            announcements: [0, 0],
        };
        score_deal(ScoringPolicy::Contree, &outcome).unwrap()
    }

    /// CON-01 (ARB-06, ARB-16) : preneur Nord (camp N-S), sauf mention.
    #[test]
    fn contree_breakdown() {
        use ContractKind::{Capot, Generale, Points};
        use Doubling::{Coinche as Contree, None as Undoubled, Surcoinche as Surcontree};
        // Réussite sans contre : la belote compte pour le contrat, qui n'est pas ajouté.
        let b = contree(Points(100), 0, Undoubled, [85, 77], Sweep::None, [20, 0]);
        assert_eq!((b.made, b.multiplier, b.credited), (true, 1, [105, 77]));
        // Chute sans contre : 162 à la défense, plus sa belote ; le preneur garde la sienne.
        let b = contree(Points(100), 0, Undoubled, [75, 87], Sweep::None, [20, 20]);
        assert_eq!((b.made, b.credited), (false, [20, 182]));
        // Litige 81/81 : chute, même si la belote atteint le contrat.
        let b = contree(Points(80), 0, Undoubled, [81, 81], Sweep::None, [20, 0]);
        assert_eq!((b.made, b.credited), (false, [20, 162]));
        // Contrée réussie : M × C ajouté, la défense ne garde que sa belote.
        let b = contree(Points(90), 1, Contree, [70, 92], Sweep::None, [0, 20]);
        assert_eq!((b.made, b.multiplier, b.credited), (true, 2, [0, 92 + 180 + 20]));
        // Surcontrée chutée.
        let b = contree(Points(120), 0, Surcontree, [100, 62], Sweep::None, [0, 20]);
        assert_eq!((b.multiplier, b.credited), (4, [0, 162 + 480 + 20]));
        // Capot non annoncé du camp preneur, partenaire compris : dernier pli à 100.
        let b = contree(Points(80), 0, Undoubled, [162, 0], Sweep::Team(0), [0, 0]);
        assert_eq!((b.capot_bonus, b.credited), ([90, 0], [252, 0]));
        // Capot de la défense : chute, 162 fixe, pas de prime.
        let b = contree(Points(80), 0, Contree, [0, 162], Sweep::Team(1), [0, 0]);
        assert_eq!((b.made, b.capot_bonus, b.credited), (false, [0, 0], [0, 162 + 160]));
        // Capot annoncé (260) : objectif en plis.
        let b = contree(Capot(260), 0, Undoubled, [162, 0], Sweep::Team(0), [20, 0]);
        assert_eq!((b.made, b.contract_value, b.credited), (true, 260, [272, 0]));
        let b = contree(Capot(260), 0, Contree, [162, 0], Sweep::Team(0), [0, 0]);
        assert_eq!(b.credited, [252 + 520, 0]);
        let b = contree(Capot(260), 0, Contree, [152, 10], Sweep::None, [0, 0]);
        assert_eq!((b.made, b.credited), (false, [0, 162 + 520]));
        // Générale non annoncée d'un joueur du camp preneur : dernier pli à 350.
        for seat in [0, 2] {
            let b = contree(Points(80), 0, Undoubled, [162, 0], Sweep::Player(seat), [0, 0]);
            assert_eq!((b.capot_bonus, b.credited), ([340, 0], [502, 0]), "siège {seat}");
        }
        // Générale annoncée par Est (ARB-16) : 502 + B_T réussie.
        let b = contree(Generale, 1, Undoubled, [0, 162], Sweep::Player(1), [20, 20]);
        assert_eq!((b.made, b.contract_value, b.credited), (true, 500, [20, 522]));
        // Les huit plis du partenaire, ou du camp : chute, 162 + B_D, contrat non ajouté.
        for sweep in [Sweep::Player(3), Sweep::Team(1)] {
            let b = contree(Generale, 1, Undoubled, [0, 162], sweep, [20, 0]);
            assert_eq!((b.made, b.capot_bonus, b.credited), (false, [0, 0], [182, 0]), "{sweep:?}");
        }
    }

    /// Ce que la contrée ne connaît pas est refusé, sans score de repli.
    #[test]
    fn contree_refuses_what_it_does_not_have() {
        let outcome = |kind, doubling, announcements| DealOutcome {
            contract: ScoredContract { kind, team: 0, declarer: 0, doubling },
            trick_points: [100, 62],
            sweep: Sweep::None,
            belote: [0, 0],
            announcements,
        };
        let refused = |o: DealOutcome| score_deal(ScoringPolicy::Contree, &o).is_err();
        assert!(!refused(outcome(ContractKind::Points(80), Doubling::None, [0, 0])));
        assert!(refused(outcome(ContractKind::Points(80), Doubling::None, [20, 0])), "annonces");
        assert!(refused(outcome(ContractKind::Capot(250), Doubling::None, [0, 0])), "capot à 250");
        assert!(refused(outcome(ContractKind::Generale, Doubling::Coinche, [0, 0])), "générale contrée");
        assert!(refused(outcome(ContractKind::Take, Doubling::None, [0, 0])), "prise classique");
    }

    /// Aucune donne de contrée n'a un score négatif ni nul pour les deux camps.
    #[test]
    fn contree_scores_are_never_negative() {
        let mut checked = 0;
        let kinds = (8..=16u16).map(|v| ContractKind::Points(v * 10)).chain([ContractKind::Capot(260), ContractKind::Generale]);
        for kind in kinds {
            for declarer in 0..4u8 {
                let team = declarer % 2;
                let doublings: &[Doubling] = if kind == ContractKind::Generale {
                    &[Doubling::None]
                } else {
                    &[Doubling::None, Doubling::Coinche, Doubling::Surcoinche]
                };
                for &doubling in doublings {
                    for p in (0..=162i16).step_by(3) {
                        for sweep in [Sweep::None, Sweep::Team(0), Sweep::Team(1), Sweep::Player(declarer), Sweep::Player((declarer + 2) % 4)] {
                            let pts = match sweep.team() {
                                Some(0) => [162, 0],
                                Some(_) => [0, 162],
                                None => [p, 162 - p],
                            };
                            for b in [[0, 0], [20, 0], [0, 20]] {
                                let s = contree(kind, declarer, doubling, pts, sweep, b);
                                assert!(s.credited.iter().all(|&x| x >= 0), "{kind:?} {pts:?} {s:?}");
                                assert!(s.credited[0] + s.credited[1] >= TOTAL_PTS, "{kind:?} {pts:?} {s:?}");
                                assert_eq!(s.made, s.credited[team as usize] > b[team as usize], "{kind:?} {pts:?} {s:?}");
                                checked += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 20_000, "{checked}");
    }

    fn classic(team: u8, p: [i16; 2], sweep: Sweep, b: [i16; 2], a: [i16; 2]) -> ScoreBreakdown {
        let outcome = DealOutcome {
            contract: ScoredContract { kind: ContractKind::Take, team, declarer: team, doubling: Doubling::None },
            trick_points: p,
            sweep,
            belote: b,
            announcements: a,
        };
        score_deal(ScoringPolicy::Classic, &outcome).unwrap()
    }

    /// CLA-02 (§7.3, ARB-08) : preneur Nord-Sud, sauf mention.
    #[test]
    fn classic_breakdown() {
        // Réussite : tout se garde, sans contrat ajouté.
        let b = classic(0, [100, 62], Sweep::None, [20, 0], [50, 20]);
        assert_eq!((b.made, b.contract_value, b.credited), (true, 0, [170, 82]));
        // 82 tout juste, belote adverse : réussi (S15).
        let b = classic(0, [82, 80], Sweep::None, [0, 20], [0, 0]);
        assert_eq!((b.made, b.credited), (true, [82, 100]));
        // 81/81 : chute sans report, même avec belote et annonces du preneur.
        let b = classic(0, [81, 81], Sweep::None, [20, 0], [100, 0]);
        assert_eq!((b.made, b.announcements, b.credited), (false, [0, 0], [20, 162]));
        // 80 + belote : la belote ne fait pas réussir. Annonces de la défense gardées.
        let b = classic(1, [62, 80], Sweep::None, [0, 20], [20, 0]);
        assert_eq!((b.made, b.credited), (false, [162 + 20, 20]));
        // Capot du preneur, partenaire compris, ou d'un seul joueur (pas de générale) : 252.
        for sweep in [Sweep::Team(0), Sweep::Player(0), Sweep::Player(2)] {
            let b = classic(0, [162, 0], sweep, [0, 0], [0, 0]);
            assert_eq!((b.capot_bonus, b.credited), ([90, 0], [252, 0]), "{sweep:?}");
        }
        // Capot de la défense : 162 + 90 (ARB-08), et sa belote.
        let b = classic(0, [0, 162], Sweep::Team(1), [0, 20], [50, 0]);
        assert_eq!((b.made, b.capot_bonus, b.credited), (false, [0, 90], [0, 272]));
    }

    #[test]
    fn classic_refuses_what_it_does_not_have() {
        let refused = |kind, doubling| {
            let outcome = DealOutcome {
                contract: ScoredContract { kind, team: 0, declarer: 0, doubling },
                trick_points: [100, 62],
                sweep: Sweep::None,
                belote: [0, 0],
                announcements: [0, 0],
            };
            score_deal(ScoringPolicy::Classic, &outcome).is_err()
        };
        assert!(!refused(ContractKind::Take, Doubling::None));
        assert!(refused(ContractKind::Take, Doubling::Coinche), "contre");
        assert!(refused(ContractKind::Points(80), Doubling::None), "contrat en points");
        assert!(refused(ContractKind::Capot(250), Doubling::None), "capot");
        assert!(refused(ContractKind::Generale, Doubling::None), "générale");
    }

    /// Aucune donne classique n'a un score négatif ; la réussite ne dépend que de P_T.
    #[test]
    fn classic_scores_are_never_negative() {
        let mut checked = 0;
        for team in 0..2u8 {
            for p in 0..=162i16 {
                for sweep in [Sweep::None, Sweep::Team(0), Sweep::Team(1), Sweep::Player(team)] {
                    let pts = match sweep.team() {
                        Some(0) => [162, 0],
                        Some(_) => [0, 162],
                        None => [p, 162 - p],
                    };
                    for b in [[0, 0], [20, 0], [0, 20]] {
                        for a in [[0, 0], [50, 0], [0, 20], [100, 100]] {
                            let s = classic(team, pts, sweep, b, a);
                            assert!(s.credited.iter().all(|&x| x >= 0) && s.credited[0] + s.credited[1] >= TOTAL_PTS, "{pts:?} {s:?}");
                            assert_eq!(s.made, pts[team as usize] >= 82);
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert!(checked > 10_000, "{checked}");
    }

    /// GEN-02 (ARB-07, ARB-10) : déclarant Est (camp E-O).
    #[test]
    fn coinche_generale_breakdown() {
        use Doubling::None as Undoubled;
        let g = |p, sweep, b, a| coinche(ContractKind::Generale, 1, Undoubled, p, sweep, b, a);
        // Réussie : 662 + annonces et belote du preneur ; la défense garde sa belote.
        let b = g([0, 162], Sweep::Player(1), [20, 0], [0, 50]);
        assert_eq!((b.made, b.contract_value, b.multiplier), (true, 500, 1));
        assert_eq!(b.credited, [20, 162 + 500 + 50]);
        // Huit plis du camp dont un du partenaire, ou les huit du partenaire : chute.
        for sweep in [Sweep::Team(1), Sweep::Player(3)] {
            let b = g([0, 162], sweep, [0, 20], [0, 0]);
            assert_eq!((b.made, b.credited), (false, [662, 20]), "{sweep:?}");
        }
        // Chute ordinaire, annonces de la défense comprises.
        let b = g([40, 122], Sweep::None, [20, 0], [100, 0]);
        assert_eq!((b.made, b.credited, b.announcements), (false, [162 + 500 + 100 + 20, 0], [100, 0]));
        // Capot de la défense : aucune prime (ARB-07).
        let b = g([162, 0], Sweep::Team(0), [0, 0], [0, 0]);
        assert_eq!((b.made, b.capot_bonus, b.credited), (false, [0, 0], [662, 0]));
        // Coinchée ou surcoinchée : n'existe pas (ARB-10).
        for doubling in [Doubling::Coinche, Doubling::Surcoinche] {
            let outcome = DealOutcome {
                contract: ScoredContract { kind: ContractKind::Generale, team: 1, declarer: 1, doubling },
                trick_points: [0, 162],
                sweep: Sweep::Player(1),
                belote: [0, 0],
                announcements: [0, 0],
            };
            assert!(score_deal(ScoringPolicy::Coinche, &outcome).is_err(), "{doubling:?}");
        }
    }

    #[test]
    fn coinche_breakdown_explains_each_case() {
        use ContractKind::*;
        use Doubling::*;
        // Réussite ordinaire : chacun garde ses points, belote et annonces.
        let b = coinche(Points(110), 1, None, [72, 90], Sweep::None, [0, 20], [0, 0]);
        assert_eq!((b.made, b.contract_value, b.multiplier), (true, 110, 1));
        assert_eq!((b.belote, b.capot_bonus, b.credited), ([0, 20], [0, 0], [72, 220]));
        // Réussite surcoinchée : T = 4 × (P + C + A + B), la défense garde sa belote
        // (ARB-05 a : ses annonces sont perdues).
        let b = coinche(Points(100), 0, Surcoinche, [112, 50], Sweep::None, [0, 20], [0, 50]);
        assert_eq!((b.multiplier, b.announcements, b.credited), (4, [0, 0], [848, 20]));
        // Chute : le preneur garde sa belote, perd ses annonces ; la défense prend
        // M × (162 + C + A_D + B_D). ARB-05 c : la belote de la défense est multipliée.
        let b = coinche(Points(140), 0, Coinche, [90, 72], Sweep::None, [20, 0], [20, 0]);
        assert!(!b.made, "90 + 20 + 20 < 140");
        assert_eq!((b.announcements, b.belote, b.credited), ([0, 0], [20, 0], [20, 2 * (162 + 140)]));
        // Les mêmes annonces et belote font réussir un contrat à 120 (130 ≥ 120).
        let b = coinche(Points(120), 0, Coinche, [90, 72], Sweep::None, [20, 0], [20, 0]);
        assert_eq!((b.made, b.credited), (true, [2 * (90 + 120 + 20 + 20), 0]));
        let b = coinche(Points(120), 0, Coinche, [90, 72], Sweep::None, [0, 20], [0, 0]);
        assert_eq!(b.credited, [0, 2 * (162 + 120 + 20)]);
        // ARB-05 b : capot de la défense, prime de 90 dans l'assiette multipliée.
        let b = coinche(Points(100), 1, Coinche, [162, 0], Sweep::Team(0), [0, 0], [0, 0]);
        assert_eq!((b.made, b.capot_bonus, b.credited), (false, [90, 0], [704, 0]));
        // Capot spontané du preneur : base 162, aucune prime, contrat inchangé.
        let b = coinche(Points(100), 0, None, [162, 0], Sweep::Team(0), [0, 0], [0, 0]);
        assert_eq!((b.made, b.capot_bonus, b.credited), (true, [0, 0], [262, 0]));
        // Générale spontanée du partenaire : détectée, contrat et score inchangés.
        let b = coinche(Points(100), 0, None, [162, 0], Sweep::Player(2), [0, 0], [0, 0]);
        assert_eq!((b.sweep, b.credited), (Sweep::Player(2), [262, 0]));
        // Capot annoncé : objectif en plis, 162 + 250.
        let b = coinche(Capot(250), 0, None, [162, 0], Sweep::Team(0), [0, 0], [0, 0]);
        assert_eq!((b.made, b.credited), (true, [412, 0]));
        let b = coinche(Capot(250), 0, None, [152, 10], Sweep::None, [20, 0], [0, 0]);
        assert_eq!((b.made, b.credited), (false, [20, 162 + 250]));
        // 81/81 : chute, même si annonces et belote atteignent le contrat.
        let b = coinche(Points(80), 0, None, [81, 81], Sweep::None, [20, 0], [50, 0]);
        assert_eq!((b.made, b.credited), (false, [20, 242]));
    }

    /// Propriété du ticket : aucune donne n'a un score négatif, sur toutes les
    /// combinaisons de contrat, contre, points, capot, belote et annonces.
    #[test]
    fn coinche_scores_are_never_negative() {
        let mut checked = 0;
        for kind in (8..=16u16).map(|v| ContractKind::Points(v * 10)).chain([ContractKind::Capot(250)]) {
            for team in 0..2u8 {
                for doubling in [Doubling::None, Doubling::Coinche, Doubling::Surcoinche] {
                    for p in (0..=162i16).step_by(3) {
                        for sweep in [Sweep::None, Sweep::Team(0), Sweep::Team(1), Sweep::Player(team)] {
                            let pts = match sweep.team() {
                                Some(0) => [162, 0],
                                Some(_) => [0, 162],
                                None => [p, 162 - p],
                            };
                            for b in [[0, 0], [20, 0], [0, 20]] {
                                for a in [[0, 0], [20, 0], [0, 50], [100, 100]] {
                                    let s = coinche(kind, team, doubling, pts, sweep, b, a);
                                    assert!(s.credited.iter().all(|&x| x >= 0), "{kind:?} {pts:?} {s:?}");
                                    assert!(s.credited[0] + s.credited[1] > 0);
                                    checked += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 100_000, "{checked}");
    }

    #[test]
    fn sweep_is_read_from_tricks_by_player() {
        assert_eq!(Sweep::from_tricks_by_player([2, 2, 2, 2]), Sweep::None);
        assert_eq!(Sweep::from_tricks_by_player([5, 0, 3, 0]), Sweep::Team(0));
        assert_eq!(Sweep::from_tricks_by_player([0, 1, 0, 7]), Sweep::Team(1));
        assert_eq!(Sweep::from_tricks_by_player([0, 0, 8, 0]), Sweep::Player(2));
        assert_eq!(Sweep::Player(3).team(), Some(1));
        assert_eq!(Sweep::None.team(), None);
    }

    /// §7.4 : « aucun score lors d'une donne annulée », sous chaque profil. Avant ce
    /// correctif, la coinche de tes règles marquait [0, 162] (chute d'un contrat à 0) et la
    /// classique refusait la donne.
    #[test]
    fn a_voided_deal_scores_nothing_under_every_profile() {
        use crate::ruleset::RulesetId;
        for id in [0u8, 8, 15, 16, 20, 24, 33] {
            let mut s = GameState::new(0, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
            s.ruleset = RulesetId::from_raw(id);
            s.phase = Phase::Done;
            let b = deal_breakdown(&s).unwrap_or_else(|e| panic!("règles {id} : {e}"));
            assert_eq!(b.credited, [0, 0], "règles {id}");
            // Le barème historique dit `made` sur une donne sans contrat ; inchangé.
            assert_eq!(b.made, id == 0, "règles {id}");
            assert_eq!(compute_deal_score(&s).scores, [0, 0]);
        }
    }

    #[test]
    fn a_state_without_a_scoring_policy_is_refused() {
        use crate::ruleset::RulesetId;
        let mut state = make_scored_state(0, 10, 1, 0, 100, 62, 5, 0, 0);
        assert_eq!(scoring_policy(&state), Ok(ScoringPolicy::Legacy));
        // Octet brut qui ne désigne aucune règle.
        state.ruleset = RulesetId::from_raw(255);
        assert_eq!(deal_breakdown(&state), Err(ScoringError::InvalidRuleset(255)));
        // house_contree sans option (2 × 8) : marqué depuis CON-01, contrat non ajouté.
        state.ruleset = RulesetId::from_raw(16);
        assert_eq!(deal_breakdown(&state).map(|b| b.credited), Ok([100, 62]));
        // house_classic sans option (3 × 8) : marqué depuis CLA-02, mais seulement une prise.
        state.ruleset = RulesetId::from_raw(24);
        assert!(matches!(deal_breakdown(&state), Err(ScoringError::Unsupported { policy: ScoringPolicy::Classic, .. })));
        let take = GameState { contract: Contract { value: crate::classic::TAKE_VALUE, ..state.contract }, ..state };
        assert_eq!(deal_breakdown(&take).map(|b| b.credited), Ok([100, 62]));
        // house_coinche sans option (8) : marqué depuis SCO-01.
        state.ruleset = RulesetId::from_raw(8);
        assert_eq!(deal_breakdown(&state).map(|b| b.credited), Ok([200, 62]));
    }

    #[test]
    fn deal_score_is_flat_below_the_contract() {
        // La propriété qui rend les points cartes trompeurs : sous le seuil, ils
        // ne valent RIEN. La défense qui fait chuter encaisse 162 + contrat quel
        // que soit le partage réel des plis, donc un coup qui « perd 30 points
        // cartes » sans remettre le contrat en cause n'a rien coûté.
        let state = make_playing_state(0, 10, 1, 0); // 100♥ par N-S
        let played = [0u32; 4];
        let floor = deal_score_delta(&state, &played, 0);
        for ns in 1..100i16 {
            assert_eq!(
                deal_score_delta(&state, &played, ns),
                floor,
                "le score bouge à {ns} points cartes, sous un contrat à 100"
            );
        }
    }

    #[test]
    fn deal_score_step_at_the_threshold_is_four_times_the_contract() {
        // Et la contrepartie : au seuil, UN point carte vaut `4V`. C'est ce qui
        // fait qu'un coup noté « −3 points cartes » peut coûter 400 points de
        // score. Vérifié sur tous les paliers, contrat normal non contré.
        for contract in [80i16, 90, 100, 110, 120, 130, 140, 150, 160] {
            let value = (contract / 10) as u8;
            let state = make_playing_state(0, value, 1, 0);
            let played = [0u32; 4];
            let below = deal_score_delta(&state, &played, contract - 1);
            let at = deal_score_delta(&state, &played, contract);
            assert_eq!(
                at - below,
                4 * contract,
                "la marche d'un contrat à {contract} devrait valoir 4V"
            );
        }
    }

    #[test]
    fn deal_score_step_is_the_largest_jump_of_the_scale() {
        // La marche doit valoir `4V` sur un contrat normal et `2(162 + V·mult)`
        // sous coinche — c'est-à-dire beaucoup plus, ce qui est tout l'intérêt :
        // un seuil absolu ne peut pas servir les deux régimes. Écrit ici en
        // formule fermée, alors que `deal_score_step` scanne le barème : si les
        // deux divergent, c'est le barème qui a bougé et le seuil de Rejouer
        // avec lui.
        let played = [0u32; 4];
        for contract in [80i16, 100, 120, 160] {
            let value = (contract / 10) as u8;
            for taker_team in 0..2u8 {
                for (coinche, mult) in [(0u8, 0i16), (1, 2), (2, 3)] {
                    let state = make_playing_state(taker_team, value, 1, coinche);
                    let expect = if coinche == 0 {
                        4 * contract
                    } else {
                        2 * (TOTAL_PTS + contract * mult)
                    };
                    assert_eq!(
                        deal_score_step(&state, &played),
                        expect,
                        "contrat {contract}, preneur {taker_team}, coinche {coinche}"
                    );
                }
            }
        }
        // Et elle est bien le plus grand saut : aucune paire de points cartes
        // voisins ne la dépasse.
        let state = make_playing_state(1, 12, 1, 1);
        let step = deal_score_step(&state, &played);
        for ns in 1..=CAPOT_PTS {
            let jump =
                (deal_score_delta(&state, &played, ns) - deal_score_delta(&state, &played, ns - 1))
                    .abs();
            assert!(jump <= step, "saut de {jump} à {ns} points, marche annoncée {step}");
        }
    }

    #[test]
    fn deal_score_delta_agrees_with_the_terminal_scoring() {
        // `deal_score_delta` sert à lire une valeur DD *avant* la fin de la
        // donne ; elle doit rendre exactement ce que `compute_deal_score` dira
        // une fois la donne finie. Si les deux divergent, une page d'analyse
        // annonce un écart que la feuille de marque contredira.
        // `(points cartes du preneur, plis du preneur)` **cohérents entre eux** :
        // un capot réalisé vaut 252 points cartes et non 162, et zéro pli vaut
        // zéro point. Une première version de ce test passait 162 points avec 8
        // plis — un état qu'aucune donne ne produit, et sur lequel
        // `total_card_points` n'a aucune raison de tomber juste.
        for contract in [80i16, 100, 130, 160] {
            for taker_team in 0..2u8 {
                for coinche in 0..3u8 {
                    for (taker_pts, taker_tricks) in
                        [(0i16, 0u8), (40, 2), (contract - 1, 4), (contract, 4), (152, 7), (252, 8)]
                    {
                        let value = (contract / 10) as u8;
                        let total = if taker_pts == 252 || taker_pts == 0 {
                            CAPOT_PTS
                        } else {
                            TOTAL_PTS
                        };
                        let defense_pts = total - taker_pts;
                        let terminal = make_scored_state(
                            taker_team,
                            value,
                            1,
                            coinche,
                            taker_pts as u8,
                            defense_pts as u8,
                            taker_tricks,
                            0,
                            0,
                        );
                        let expected = {
                            let s = compute_deal_score(&terminal);
                            s.scores[0] - s.scores[1]
                        };
                        let mut playing = make_playing_state(taker_team, value, 1, coinche);
                        playing.tricks_won = terminal.tricks_won;
                        let ns_pts = if taker_team == 0 { taker_pts } else { defense_pts };
                        assert_eq!(
                            deal_score_delta(&playing, &[0u32; 4], ns_pts),
                            expected,
                            "contrat {contract}, preneur {taker_team}, coinche {coinche}, \
                             preneur à {taker_pts} points cartes"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn final_belote_sees_a_holding_the_state_has_not_scored_yet() {
        // `state.belote` ne compte que ce qui a déjà été joué ; `final_belote`
        // regarde `hands | played_by`. Les deux moitiés doivent compter : la
        // carte encore en main, et celle déjà posée.
        let trump = 1u8; // ♥ → Dame = 12, Roi = 13
        let (dame, roi) = (trump * 8 + 4, trump * 8 + 5);

        let mut hands = [0u32; 4];
        hands[1] = (1 << dame) | (1 << roi); // Est tient les deux
        assert_eq!(final_belote(&hands, &[0; 4], trump), [0, 20]);

        // La Dame est déjà tombée : la belote reste acquise à Est-Ouest.
        let mut hands = [0u32; 4];
        hands[1] = 1 << roi;
        let mut played = [0u32; 4];
        played[1] = 1 << dame;
        assert_eq!(final_belote(&hands, &played, trump), [0, 20]);

        // Partagée entre les deux partenaires : ce n'est pas une belote.
        let mut hands = [0u32; 4];
        hands[1] = 1 << dame;
        hands[3] = 1 << roi;
        assert_eq!(final_belote(&hands, &[0; 4], trump), [0, 0]);
    }

    #[test]
    fn test_scores_are_exact_never_rounded() {
        // Le moteur ne marque plus à la dizaine (2026-07-31). Une donne dont la somme ne tombe
        // pas rond reste telle quelle des deux côtés — c'est ce test qui casse si un arrondi
        // revient quelque part.
        let state = make_scored_state(0, 8, 1, 0, 87, 75, 5, 0, 0);
        let score = compute_deal_score(&state);
        assert_eq!(score.scores[0], 167); // 87 + 80, et non 170
        assert_eq!(score.scores[1], 75); //  et non 80
    }

    #[test]
    fn test_chute_marks_the_whole_162() {
        // La défense prend tous les points cartes de la donne. Sans arrondi ces 162 se voient
        // enfin dans la marque : 162 + contrat×mult + belote, au point près.
        for contract in [80i16, 90, 100, 110, 120, 130, 140, 150, 160, 250] {
            let value = if contract == 250 { 25u8 } else { (contract / 10) as u8 };
            for mult in 1..=3 {
                for belote in [0i16, 20, 40] {
                    let taker_belote = if belote >= 20 { 2 } else { 0 };
                    let defense_belote = if belote == 40 { 2 } else { 0 };
                    let state = make_scored_state(
                        0,
                        value,
                        1,
                        (mult - 1) as u8,
                        20,
                        142,
                        1,
                        taker_belote,
                        defense_belote,
                    );
                    let score = compute_deal_score(&state);
                    assert_eq!(score.scores[0], 0);
                    assert_eq!(score.scores[1], TOTAL_PTS + contract * mult + belote);
                }
            }
        }
    }

    #[test]
    fn test_standard_reussi() {
        // Taker (NS=0) bid 80 Hearts, scored 92 points (no belote), defense got 70 pts
        // (92 + 70 = 162 total)
        let state = make_scored_state(0, 8, 1, 0, 92, 70, 5, 0, 0);
        let score = compute_deal_score(&state);
        // Preneurs: 92 + 80 + 0 = 172. Défense: 70 + 0 = 70
        assert_eq!(score.scores[0], 172);
        assert_eq!(score.scores[1], 70);
    }

    #[test]
    fn test_standard_chute() {
        // Taker (NS=0) bid 100 Spades, scored 82 points, defense 80
        let state = make_scored_state(0, 10, 0, 0, 82, 80, 4, 0, 0);
        let score = compute_deal_score(&state);
        // Chute: preneurs get 0, defense gets 162 + 100 + 0 = 262
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 262);
    }

    #[test]
    fn test_contre_reussi() {
        // Taker (EW=1) bid 80 Hearts contré, scored 100 (not capot)
        let state = make_scored_state(1, 8, 1, 1, 100, 62, 5, 0, 0);
        let score = compute_deal_score(&state);
        // Contré réussi: 162 + 80×2 + 0 = 322
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 322);
    }

    #[test]
    fn test_contre_chute() {
        // Taker (NS=0) bid 100 Spades contré, scored 90
        let state = make_scored_state(0, 10, 0, 1, 90, 72, 4, 0, 0);
        let score = compute_deal_score(&state);
        // Contré chute: 162 + 100×2 + 0 = 362
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 362);
    }

    #[test]
    fn test_surcontre_reussi() {
        // Taker (NS=0) bid 80 surcontré, scored 100 (not capot)
        let state = make_scored_state(0, 8, 1, 2, 100, 62, 6, 0, 0);
        let score = compute_deal_score(&state);
        // Surcontré réussi: 162 + 80×3 + 0 = 402
        assert_eq!(score.scores[0], 402);
        assert_eq!(score.scores[1], 0);
    }

    #[test]
    fn test_capot_reussi() {
        // Taker (NS=0) bid capot Hearts, won all 8 tricks, scored 252
        let state = make_scored_state(0, 25, 1, 0, 252, 0, 8, 0, 0);
        let score = compute_deal_score(&state);
        // Capot réussi: 252 + 250 = 502
        assert_eq!(score.scores[0], 502);
        assert_eq!(score.scores[1], 0);
    }

    #[test]
    fn test_capot_chute() {
        // Taker bid capot, only won 7 tricks
        let state = make_scored_state(0, 25, 1, 0, 140, 22, 7, 0, 0);
        let score = compute_deal_score(&state);
        // Capot chute: 162 + 250 = 412
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 412);
    }

    #[test]
    fn test_capot_chute_contre() {
        let state = make_scored_state(0, 25, 1, 1, 140, 22, 7, 0, 0);
        let score = compute_deal_score(&state);
        // Capot contré chute: 162 + 250×2 = 662
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 662);
    }

    #[test]
    fn test_capot_chute_surcontre() {
        let state = make_scored_state(0, 25, 1, 2, 140, 22, 7, 0, 0);
        let score = compute_deal_score(&state);
        // Capot surcontré chute: 162 + 250×3 = 912
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 912);
    }

    #[test]
    fn test_capot_chute_with_belote() {
        // Taker bid capot, chute, taker has belote → belote prenable
        let state = make_scored_state(0, 25, 1, 0, 140, 22, 7, 2, 0);
        let score = compute_deal_score(&state);
        // Capot chute: 162 + 250 + 20 (belote) = 432
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 432);
    }

    #[test]
    fn test_capot_reussi_with_defense_belote() {
        // Taker bid capot, won all 8 tricks, defense has belote
        let state = make_scored_state(0, 25, 1, 0, 252, 0, 8, 0, 2);
        let score = compute_deal_score(&state);
        // Capot réussi: 252 + 250 + 0 (taker belote) = 502
        // Defense keeps their belote: 20
        assert_eq!(score.scores[0], 502);
        assert_eq!(score.scores[1], 20);
    }

    #[test]
    fn test_capot_contre_reussi() {
        // EW bid capot contré, won all 8 tricks
        let state = make_scored_state(1, 25, 0, 1, 252, 0, 8, 0, 0);
        let score = compute_deal_score(&state);
        // Capot contré réussi: 252 + 250×2 = 752
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 752);
    }

    #[test]
    fn test_capot_surcontre_reussi() {
        let state = make_scored_state(0, 25, 0, 2, 252, 0, 8, 0, 0);
        let score = compute_deal_score(&state);
        // Capot surcontré réussi: 252 + 250×3 = 1002
        assert_eq!(score.scores[0], 1002);
        assert_eq!(score.scores[1], 0);
    }

    #[test]
    fn test_belote_with_reussi() {
        // Taker bid 80, scored 92, has belote (20)
        // Total = 92 + 20 = 112 >= 80 → réussi
        let state = make_scored_state(0, 8, 1, 0, 92, 70, 5, 2, 0);
        let score = compute_deal_score(&state);
        // Preneurs: 92 + 80 + 20 = 192. Defense: 70 + 0 = 70
        assert_eq!(score.scores[0], 192);
        assert_eq!(score.scores[1], 70);
    }

    #[test]
    fn test_belote_saves_contract() {
        // Taker bid 100, scored 88, has belote (20). Total = 88+20 = 108 >= 100 → réussi!
        let state = make_scored_state(0, 10, 1, 0, 88, 74, 4, 2, 0);
        let score = compute_deal_score(&state);
        // réussi: 88 + 100 + 20 = 208
        assert_eq!(score.scores[0], 208);
        assert_eq!(score.scores[1], 74);
    }

    #[test]
    fn test_chute_belote_goes_to_defense() {
        // Taker bid 130, scored 82, no belote. Defense has belote (20).
        // Taker total = 82 < 130 → chute
        let state = make_scored_state(0, 13, 1, 0, 82, 80, 4, 0, 2);
        let score = compute_deal_score(&state);
        // Chute: preneurs 0, defense 162 + 130 + 20 = 312
        assert_eq!(score.scores[0], 0);
        assert_eq!(score.scores[1], 312);
    }
}
