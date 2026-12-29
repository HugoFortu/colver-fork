//! CFN v2 (X-01) : enregistrement d'une donne, sous n'importe quel profil.
//!
//! La v1 décrit une position de `upstream_legacy` (mains, plis, contrat) ; elle ne sait dire
//! ni le profil, ni le tout-atout, ni la générale, ni les annonces, ni la retourne, ni les
//! enchères passées. La v2 enregistre la donne depuis son début : les règles, la donne
//! initiale et **toutes** les actions, que le moteur rejoue par [`step_v2`]. Tout ce que
//! l'état sait (contrat, coinche, déclarations, belote, plis, phase) en découle, et une
//! action illégale est refusée à la lecture.
//!
//! Cinq sections séparées par une espace :
//!
//! ```text
//! cfn2 <règles> <donneur>:<main N>/<main E>/<main S>/<main O> <retourne> <actions>
//! ```
//!
//! - **Règles** : nom du profil, puis `+` et les options du `RulesetId`, dans l'ordre
//!   `a` (annonces), `t` (tout-atout et sans-atout), `g` (générale). Exemples :
//!   `upstream_legacy`, `house_coinche+atg`, `house_contree+g`, `house_classic`,
//!   `house_classic_announcements+a`. Seuls les identifiants qui désignent des règles sont
//!   lus.
//! - **Mains** de la donne initiale, comme en v1 : huit cartes, ou cinq en classique.
//! - **Retourne** de la classique : `<retourne>:<talon>`, le talon dans l'ordre de la donne
//!   complémentaire (onze cartes accolées) ; `-` sans retourne.
//! - **Actions**, séparées par `,` ou `/` (indifférents à la lecture ; l'écriture met `/` à
//!   la fin des enchères et de chaque pli) ; `-` s'il n'y en a pas. Le sens d'un jeton
//!   dépend de la phase :
//!   - enchères : `p` passe, `x` coinche, `xx` surcoinche, `<points><mode>` avec le mode
//!     `s h d c` (couleur), `a` (tout-atout) ou `n` (sans-atout) et les points 80 à 160,
//!     250 pour le capot, 500 pour la générale (`90h`, `120a`, `250s`, `500n`) ;
//!   - prise de la classique : `p` passe, `t` prend la retourne, `t<couleur>` choisit
//!     l'atout au second tour (`tc`) ;
//!   - déclaration au premier pli : `!-` pas d'annonce, `!4<rang>` un carré (`!4J`),
//!     `!<longueur><carte>` une suite par sa plus haute carte (`!3Ah`, `!5Kd`) ;
//!   - jeu : la carte, comme en v1 (`Ah`, `7s`).
//!
//! La v1 se lit toujours, sans changement, par `GameState::from_cfn` ; [`read`] lit les
//! deux versions.

use super::{char_to_player, char_to_rank, char_to_suit, format_card, format_hand, parse_card, parse_hand};
use super::{player_to_char, rank_to_char, suit_to_char, CfnError};
use crate::announce::{combinations, Combination, ANNOUNCE, NO_ANNOUNCEMENT};
use crate::bid_schema::{step_v2, BidAction, BidMode};
use crate::card::*;
use crate::classic::{self, CHOOSE_TRUMP, TAKE, TAKE_PASS, TALON};
use crate::ruleset::{DealPolicy, Profile, RulesetId};
use crate::state::*;

/// En-tête de la v2.
pub const HEADER: &str = "cfn2";

/// Options du `RulesetId`, dans l'ordre de leurs bits.
const OPTION_CHARS: [char; 3] = ['a', 't', 'g'];

/// Une donne enregistrée depuis son début : état initial et actions, toutes légales.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DealRecord {
    start: GameState,
    actions: Vec<u8>,
    state: GameState,
}

impl DealRecord {
    /// Donne initiale. `hands` : huit cartes par siège, ou cinq sous une règle à retourne,
    /// qui exige alors `turn_up` (la retourne et le talon, dans l'ordre de la donne
    /// complémentaire) ; les 32 cartes, chacune une fois.
    pub fn deal(
        ruleset: RulesetId,
        dealer: u8,
        hands: [CardSet; 4],
        turn_up: Option<(Card, [Card; TALON])>,
    ) -> Result<DealRecord, CfnError> {
        let rules = ruleset
            .rules()
            .ok_or_else(|| CfnError::InvalidRuleset(format!("identifiant {}", ruleset.as_u8())))?;
        if dealer > 3 {
            return Err(CfnError::InvalidDealer(dealer.to_string()));
        }
        let turned_deal = rules.deal == DealPolicy::TurnUp;
        let per_hand = if turned_deal { classic::FIRST_DEAL } else { 8 };
        for (seat, hand) in hands.iter().enumerate() {
            if hand.count_ones() as usize != per_hand {
                return Err(CfnError::WrongCardCount(format!(
                    "main {} : {} cartes au lieu de {per_hand}",
                    player_to_char(seat as u8),
                    hand.count_ones()
                )));
            }
        }
        let mut seen: CardSet = 0;
        let extra: Vec<Card> = match (turned_deal, turn_up) {
            (true, Some((turned, talon))) => core::iter::once(turned).chain(talon).collect(),
            (true, None) => return Err(CfnError::InvalidTurnUp("retourne attendue sous ces règles".into())),
            (false, Some(_)) => return Err(CfnError::InvalidTurnUp("pas de retourne sous ces règles".into())),
            (false, None) => Vec::new(),
        };
        for set in hands.iter().copied().chain(extra.iter().map(|&c| card_to_bit(c))) {
            if seen & set != 0 {
                return Err(CfnError::OverlappingCards);
            }
            seen |= set;
        }
        // Les comptes ci-dessus et l'absence de doublon donnent les 32 cartes.
        let start = if turned_deal {
            let mut deck = [0 as Card; NUM_CARDS];
            for (seat, &hand) in hands.iter().enumerate() {
                for (i, card) in CardIter(hand).enumerate() {
                    deck[seat * per_hand + i] = card;
                }
            }
            deck[4 * per_hand..].copy_from_slice(&extra);
            classic::deal_turn_up(dealer, &deck, ruleset)
        } else {
            let mut state = GameState::new(dealer, hands);
            state.ruleset = ruleset;
            state
        };
        Ok(DealRecord { start, actions: Vec::new(), state: start })
    }

    /// Enregistrement d'une donne qui commence : `start` doit être exactement l'état neuf
    /// que donnerait [`DealRecord::deal`] (par exemple celui de l'arène).
    pub fn from_start(start: &GameState) -> Result<DealRecord, CfnError> {
        let turn_up = classic::turn_up_cards(&start.hands, start.turn_up);
        let record = DealRecord::deal(start.ruleset, start.dealer, start.hands, turn_up)?;
        if record.start != *start {
            return Err(CfnError::InvalidFormat("l'état n'est pas une donne qui commence".into()));
        }
        Ok(record)
    }

    /// Joue `action` (indice de [`step_v2`]) ; refusée, sans rien changer, si elle n'est
    /// pas légale ou si la donne est finie.
    pub fn push(&mut self, action: u8) -> Result<(), CfnError> {
        let illegal = |why: String| CfnError::InvalidAction(format!("action {action} : {why}"));
        if self.state.is_terminal() {
            return Err(illegal("donne finie".into()));
        }
        let is_card = self.state.phase == Phase::Playing && !self.state.awaiting_declaration();
        // `step_v2` ne vérifie pas les cartes (il fait confiance à son appelant, comme `step`).
        if is_card && ((action as usize) >= NUM_CARDS || self.state.legal_actions() & 1 << action == 0) {
            return Err(illegal("carte illégale".into()));
        }
        let mut next = self.state;
        step_v2(&mut next, action).map_err(|e| illegal(e.to_string()))?;
        self.state = next;
        self.actions.push(action);
        Ok(())
    }

    /// État initial.
    pub fn start(&self) -> &GameState {
        &self.start
    }

    /// Actions jouées, dans l'ordre.
    pub fn actions(&self) -> &[u8] {
        &self.actions
    }

    /// État après la dernière action.
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Écrit la donne en CFN v2.
    pub fn to_cfn2(&self) -> String {
        let s = &self.start;
        let hands: Vec<String> = s.hands.iter().map(|&h| format_hand(h)).collect();
        let turn_up = match classic::turn_up_cards(&s.hands, s.turn_up) {
            Some((turned, talon)) => {
                let talon: String = talon.iter().map(|&c| format_card(c)).collect();
                format!("{}:{talon}", format_card(turned))
            }
            None => "-".into(),
        };
        let mut actions = String::new();
        let mut state = self.start;
        for &action in &self.actions {
            let token = format_action(&state, action);
            let was_auction = matches!(state.phase, Phase::Bidding | Phase::Taking);
            let was_card = state.phase == Phase::Playing && !state.awaiting_declaration();
            step_v2(&mut state, action).expect("action vérifiée à l'enregistrement");
            actions.push_str(&token);
            let ends_auction = was_auction && !matches!(state.phase, Phase::Bidding | Phase::Taking);
            let ends_trick = was_card && state.trick_count == 0;
            actions.push(if ends_auction || ends_trick { '/' } else { ',' });
        }
        actions.pop();
        if actions.is_empty() {
            actions.push('-');
        }
        format!(
            "{HEADER} {} {}:{} {turn_up} {actions}",
            format_ruleset(s.ruleset),
            player_to_char(s.dealer),
            hands.join("/")
        )
    }

    /// Lit une donne écrite en CFN v2, en rejouant ses actions.
    pub fn from_cfn2(s: &str) -> Result<DealRecord, CfnError> {
        let sections: Vec<&str> = s.split(' ').collect();
        if sections.len() != 5 || sections[0] != HEADER {
            return Err(CfnError::InvalidFormat(format!(
                "CFN v2 attendu : « {HEADER} <règles> <donne> <retourne> <actions> »"
            )));
        }
        let ruleset = parse_ruleset(sections[1])?;
        let (dealer, hands) = parse_deal(sections[2])?;
        let turn_up = parse_turn_up(sections[3])?;
        let mut record = DealRecord::deal(ruleset, dealer, hands, turn_up)?;
        if sections[4] != "-" {
            for token in sections[4].split([',', '/']) {
                let action = parse_action(&record.state, token)?;
                record.push(action)?;
            }
        }
        Ok(record)
    }
}

/// Lit un état écrit en CFN v1 (`GameState::from_cfn`, inchangé) ou v2 (rejoué).
pub fn read(s: &str) -> Result<GameState, CfnError> {
    if s.starts_with(HEADER) && s[HEADER.len()..].starts_with(' ') {
        DealRecord::from_cfn2(s).map(|r| r.state)
    } else {
        GameState::from_cfn(s)
    }
}

// ---- Règles ----

fn format_ruleset(id: RulesetId) -> String {
    let profile = id.profile().expect("règles vérifiées à l'enregistrement");
    let options: String = (0..3).filter(|i| id.as_u8() & 1 << i != 0).map(|i| OPTION_CHARS[i]).collect();
    if options.is_empty() {
        profile.name().into()
    } else {
        format!("{}+{options}", profile.name())
    }
}

fn parse_ruleset(s: &str) -> Result<RulesetId, CfnError> {
    let err = || CfnError::InvalidRuleset(s.into());
    let (name, options) = s.split_once('+').unwrap_or((s, ""));
    let profile = Profile::from_name(name).ok_or_else(err)?;
    let mut bits = 0u8;
    let mut last = None;
    for c in options.chars() {
        let i = OPTION_CHARS.iter().position(|&o| o == c).ok_or_else(err)?;
        // Ordre canonique, sans répétition : une seule écriture par règles.
        if last.is_some_and(|l| l >= i) {
            return Err(err());
        }
        last = Some(i);
        bits |= 1 << i;
    }
    if s.contains('+') && options.is_empty() {
        return Err(err());
    }
    (0..u8::MAX)
        .map(RulesetId::from_raw)
        .take_while(|id| id.as_u8() >> 3 < 8)
        .find(|id| id.profile() == Some(profile) && id.as_u8() & 7 == bits)
        .ok_or_else(err)
}

// ---- Donne ----

fn parse_deal(s: &str) -> Result<(u8, [CardSet; 4]), CfnError> {
    let (dealer, hands) =
        s.split_once(':').ok_or_else(|| CfnError::InvalidFormat("« : » manquant dans la donne".into()))?;
    let mut chars = dealer.chars();
    let dealer = match (chars.next(), chars.next()) {
        (Some(c), None) => char_to_player(c)?,
        _ => return Err(CfnError::InvalidDealer(dealer.into())),
    };
    let parts: Vec<&str> = hands.split('/').collect();
    if parts.len() != 4 {
        return Err(CfnError::InvalidHand(format!("4 mains attendues, {} lues", parts.len())));
    }
    let mut out = [0; 4];
    for (hand, part) in out.iter_mut().zip(parts) {
        *hand = parse_hand(part)?;
    }
    Ok((dealer, out))
}

fn parse_turn_up(s: &str) -> Result<Option<(Card, [Card; TALON])>, CfnError> {
    if s == "-" {
        return Ok(None);
    }
    let err = || CfnError::InvalidTurnUp(s.into());
    let (turned, talon) = s.split_once(':').ok_or_else(err)?;
    if turned.len() != 2 || talon.len() != 2 * TALON || !talon.is_ascii() {
        return Err(err());
    }
    let mut cards = [0 as Card; TALON];
    for (i, card) in cards.iter_mut().enumerate() {
        *card = parse_card(&talon[2 * i..2 * i + 2])?;
    }
    Ok(Some((parse_card(turned)?, cards)))
}

// ---- Actions ----

fn mode_char(mode: BidMode) -> char {
    match mode {
        BidMode::Suit(s) => suit_to_char(s),
        BidMode::AllTrump => 'a',
        BidMode::NoTrump => 'n',
    }
}

fn format_action(state: &GameState, action: u8) -> String {
    match state.phase {
        Phase::Bidding => match BidAction::from_index(action).expect("enchère vérifiée") {
            BidAction::Pass => "p".into(),
            BidAction::Coinche => "x".into(),
            BidAction::Surcoinche => "xx".into(),
            BidAction::Points { value, mode } => format!("{}{}", value as u16 * 10, mode_char(mode)),
            BidAction::Capot { mode } => format!("250{}", mode_char(mode)),
            BidAction::Generale { mode } => format!("500{}", mode_char(mode)),
        },
        Phase::Taking => match action {
            TAKE_PASS => "p".into(),
            TAKE => "t".into(),
            _ => format!("t{}", suit_to_char(action - CHOOSE_TRUMP)),
        },
        _ if state.awaiting_declaration() => {
            if action == NO_ANNOUNCEMENT {
                return "!-".into();
            }
            let hand = state.hands[state.current_player as usize];
            match combinations(hand).iter().nth((action - ANNOUNCE) as usize).expect("déclaration vérifiée") {
                Combination::Square { rank } => format!("!4{}", rank_to_char(rank)),
                Combination::Run { suit, len, top } => {
                    format!("!{len}{}{}", rank_to_char(top), suit_to_char(suit as u8))
                }
            }
        }
        _ => format_card(action),
    }
}

fn parse_action(state: &GameState, token: &str) -> Result<u8, CfnError> {
    let err = || CfnError::InvalidAction(format!("« {token} » ({:?})", state.phase));
    match state.phase {
        Phase::Bidding => {
            let action = match token {
                "p" => BidAction::Pass,
                "x" => BidAction::Coinche,
                "xx" => BidAction::Surcoinche,
                _ => {
                    let split = token.len().checked_sub(1).filter(|&i| token.is_char_boundary(i)).ok_or_else(err)?;
                    let (points, mode) = token.split_at(split);
                    let mode = match mode {
                        "a" => BidMode::AllTrump,
                        "n" => BidMode::NoTrump,
                        m => BidMode::Suit(char_to_suit(m.chars().next().ok_or_else(err)?).map_err(|_| err())?),
                    };
                    // Écriture canonique : pas de zéro de tête, pas de signe.
                    if points.starts_with('0') || !points.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(err());
                    }
                    match points.parse::<u16>().map_err(|_| err())? {
                        250 => BidAction::Capot { mode },
                        500 => BidAction::Generale { mode },
                        p if p % 10 == 0 && p <= 160 => BidAction::Points { value: (p / 10) as u8, mode },
                        _ => return Err(err()),
                    }
                }
            };
            action.index().ok_or_else(err)
        }
        Phase::Taking => match token {
            "p" => Ok(TAKE_PASS),
            "t" => Ok(TAKE),
            _ => match token.strip_prefix('t').map(|s| s.chars().collect::<Vec<_>>()).as_deref() {
                Some([c]) => Ok(CHOOSE_TRUMP + char_to_suit(*c).map_err(|_| err())?),
                _ => Err(err()),
            },
        },
        _ if state.awaiting_declaration() => {
            let body = token.strip_prefix('!').ok_or_else(err)?;
            if body == "-" {
                return Ok(NO_ANNOUNCEMENT);
            }
            let chars: Vec<char> = body.chars().collect();
            let wanted = match chars.as_slice() {
                ['4', r] => Combination::Square { rank: char_to_rank(*r).map_err(|_| err())? },
                [len @ '3'..='8', r, s] => Combination::Run {
                    suit: Suit::from_u8(char_to_suit(*s).map_err(|_| err())?),
                    len: *len as u8 - b'0',
                    top: char_to_rank(*r).map_err(|_| err())?,
                },
                _ => return Err(err()),
            };
            let hand = state.hands[state.current_player as usize];
            let k = combinations(hand).iter().position(|c| c == wanted).ok_or_else(err)?;
            Ok(ANNOUNCE + k as u8)
        }
        Phase::Playing if token.len() == 2 => parse_card(token).map_err(|_| err()),
        _ => Err(err()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::announce::declaration_mask;
    use crate::bid_schema::legal_bid_mask;
    use crate::ruleset::{Options, Ruleset};
    use rand::rngs::StdRng;
    use rand::{Rng, SeedableRng};

    /// Tous les identifiants qui désignent des règles.
    fn every_ruleset() -> Vec<RulesetId> {
        (0..64).map(RulesetId::from_raw).filter(|id| id.rules().is_some()).collect()
    }

    fn id(profile: Profile, announcements: bool, all_trump_no_trump: bool, generale: bool) -> RulesetId {
        let options = Options { announcements, all_trump_no_trump, generale, ..Options::defaults(profile) };
        Ruleset::check(profile, options).unwrap().id()
    }

    /// Actions légales de l'état, quelle que soit la phase, en indices de `step_v2`.
    fn legal(state: &GameState) -> Vec<u8> {
        match state.phase {
            Phase::Bidding => legal_bid_mask(state).indices().collect(),
            Phase::Taking => (0..8).filter(|a| classic::legal_takes(state) & 1 << a != 0).collect(),
            Phase::Playing if state.awaiting_declaration() => {
                (0..8).filter(|k| declaration_mask(state) & 1 << k != 0).map(|k| NO_ANNOUNCEMENT + k).collect()
            }
            Phase::Playing => CardIter(state.legal_actions() as u32).collect(),
            Phase::Done => Vec::new(),
        }
    }

    fn random_start(ruleset: RulesetId, rng: &mut StdRng) -> GameState {
        let dealer = rng.gen_range(0..4);
        if ruleset.rules().unwrap().deal == DealPolicy::TurnUp {
            classic::deal_random_turn_up(dealer, ruleset, rng)
        } else {
            let mut s = GameState::deal_random(dealer, rng);
            s.ruleset = ruleset;
            s
        }
    }

    /// Les enchères au hasard passent trop souvent : on enchérit trois fois sur quatre quand
    /// on le peut, pour que les donnes se jouent.
    fn random_action(state: &GameState, rng: &mut StdRng) -> u8 {
        let actions = legal(state);
        let bids: Vec<u8> = actions.iter().copied().filter(|&a| a != 0).collect();
        // En classique, on prend moins souvent, pour que le second tour arrive.
        let eager = if state.phase == Phase::Taking { 0.4 } else { 0.75 };
        if matches!(state.phase, Phase::Bidding | Phase::Taking) && !bids.is_empty() && rng.gen_bool(eager) {
            // Le plus souvent une petite enchère, pour laisser parler les autres ; parfois
            // n'importe laquelle (tout-atout, capot, générale, coinche).
            let few = if rng.gen_bool(0.3) { bids.len() } else { bids.len().min(4) };
            return bids[rng.gen_range(0..few)];
        }
        if state.phase == Phase::Taking {
            return TAKE_PASS;
        }
        actions[rng.gen_range(0..actions.len())]
    }

    #[test]
    fn every_ruleset_writes_and_reads_back_at_every_step() {
        let mut rng = StdRng::seed_from_u64(0xCF2_0001);
        let mut played = 0;
        // Formes rencontrées : tout-atout ou sans-atout, générale, coinche, surcoinche,
        // annonce, choix d'atout au second tour.
        let mut seen = [false; 6];
        for ruleset in every_ruleset() {
            for _ in 0..40 {
                let start = random_start(ruleset, &mut rng);
                let mut record = DealRecord::from_start(&start).unwrap();
                loop {
                    let text = record.to_cfn2();
                    let back = DealRecord::from_cfn2(&text).unwrap_or_else(|e| panic!("{text} : {e}"));
                    assert_eq!(back, record, "{text}");
                    assert_eq!(back.to_cfn2(), text);
                    assert_eq!(read(&text).unwrap(), *record.state());
                    if record.state().is_terminal() {
                        break;
                    }
                    let state = *record.state();
                    let action = random_action(&state, &mut rng);
                    if state.phase == Phase::Bidding {
                        let bid = BidAction::from_index(action).unwrap();
                        seen[0] |= matches!(bid.mode(), Some(BidMode::AllTrump | BidMode::NoTrump));
                        seen[1] |= matches!(bid, BidAction::Generale { .. });
                        seen[2] |= bid == BidAction::Coinche;
                        seen[3] |= bid == BidAction::Surcoinche;
                    }
                    seen[4] |= state.awaiting_declaration() && action >= ANNOUNCE;
                    seen[5] |= state.phase == Phase::Taking && action >= CHOOSE_TRUMP;
                    record.push(action).unwrap();
                }
                played += usize::from(record.state().contract.value != 0);
            }
        }
        assert!(played > 200, "{played} donnes jouées seulement");
        assert_eq!(seen, [true; 6], "formes non rencontrées");
    }

    /// Le rejeu donne l'état de la boucle de jeu, action par action.
    #[test]
    fn the_replayed_state_is_the_played_state() {
        let mut rng = StdRng::seed_from_u64(0xCF2_0002);
        for ruleset in every_ruleset() {
            for _ in 0..20 {
                let mut state = random_start(ruleset, &mut rng);
                let mut record = DealRecord::from_start(&state).unwrap();
                while !state.is_terminal() {
                    let action = random_action(&state, &mut rng);
                    step_v2(&mut state, action).unwrap();
                    record.push(action).unwrap();
                }
                let back = DealRecord::from_cfn2(&record.to_cfn2()).unwrap();
                assert_eq!(*back.state(), state);
                if state.contract.value != 0 {
                    assert_eq!(back.state().deal_breakdown(), state.deal_breakdown());
                }
            }
        }
    }

    /// La v1 se lit sans changement, par `read` comme par `from_cfn`.
    #[test]
    fn v1_strings_read_unchanged() {
        let mut rng = StdRng::seed_from_u64(0xCF2_0003);
        for _ in 0..300 {
            let mut state = GameState::deal_random(rng.gen_range(0..4), &mut rng);
            let stop = rng.gen_range(0..44);
            for _ in 0..stop {
                if state.is_terminal() {
                    break;
                }
                let actions = legal(&state);
                state.step(actions[rng.gen_range(0..actions.len())]);
            }
            let v1 = state.to_cfn();
            assert!(!v1.starts_with(HEADER));
            assert_eq!(read(&v1), GameState::from_cfn(&v1));
        }
        let v1 = "N:AKQJT987.../.AKQJT987../..AKQJT987./...AKQJT987 - 80hNS";
        assert_eq!(read(v1), GameState::from_cfn(v1));
        assert!(read(v1).is_ok());
    }

    #[test]
    fn rulesets_are_written_by_name_and_options() {
        let cases = [
            (RulesetId::UPSTREAM_LEGACY, "upstream_legacy"),
            (id(Profile::HouseCoinche, true, true, true), "house_coinche+atg"),
            (id(Profile::HouseCoinche, false, true, false), "house_coinche+t"),
            (id(Profile::HouseContree, false, false, true), "house_contree+g"),
            (id(Profile::HouseClassic, false, false, false), "house_classic"),
            (id(Profile::HouseClassicAnnouncements, true, false, false), "house_classic_announcements+a"),
        ];
        for (ruleset, text) in cases {
            assert_eq!(format_ruleset(ruleset), text);
            assert_eq!(parse_ruleset(text), Ok(ruleset));
        }
        for ruleset in every_ruleset() {
            assert_eq!(parse_ruleset(&format_ruleset(ruleset)), Ok(ruleset));
        }
        // Options inconnues, répétées, hors d'ordre, ou interdites au profil.
        for bad in ["house_coinche+ga", "house_coinche+aa", "house_coinche+", "house_coinche+z", "colver", "house_classic+a", "upstream_legacy+t"] {
            assert!(matches!(parse_ruleset(bad), Err(CfnError::InvalidRuleset(_))), "{bad}");
        }
    }

    /// Fixture écrite une fois pour toutes, rejouée de bout en bout : la donne de CLA-04
    /// (belote classique avec annonces). Ouest donne ; Nord prend trèfle au second tour sans
    /// en avoir ; Est-Ouest ont les huit atouts et tous les maîtres, et font le capot.
    /// Annonces : tierces de Nord (9♠), d'Est (9♣), de Sud (R♦) et d'Ouest (A♣), la plus
    /// forte : Est-Ouest marquent leurs deux tierces (40), celles du preneur sont perdues.
    /// Ouest a la belote (D R♣). Chute avec capot de la défense : 0 contre
    /// 162 + 90 + 20 + 40 = 312.
    const CLASSIC_DEFENSE_CAPOT: &str = "cfn2 house_classic_announcements+a \
        W:987.87../ATK.A..7/QJ.QJ9../.TK.AT.Q 7d:8d9d8c9cJcJdQdKdKcTcAc \
        p,p,p,p,tc/!39s,7s,!39c,Ks,!3Kd,Js,!3Ac,Kh/Ts,Qs,Th,8s/As,9h,Td,9s/Ah,Jh,Ad,7h/\
        7c,Qh,Qc,8h/Kc,7d,9c,Jd/8c,Qd,Tc,8d/Ac,9d,Jc,Kd";

    #[test]
    fn a_written_classic_deal_replays_to_its_score() {
        let record = DealRecord::from_cfn2(CLASSIC_DEFENSE_CAPOT).unwrap();
        let s = record.state();
        assert!(s.is_terminal());
        assert_eq!((s.last_bidder, s.contract.trump, s.tricks_won), (0, 3, [0, 8]));
        let b = s.deal_breakdown().unwrap();
        assert!(!b.made);
        assert_eq!(b.capot_bonus, [0, 90]);
        assert_eq!(b.belote, [0, 20]);
        assert_eq!(b.announcements, [0, 40]);
        assert_eq!(b.credited, [0, 312]);
        assert_eq!(record.to_cfn2(), CLASSIC_DEFENSE_CAPOT);
        // Mi-chemin : après la prise, Nord a la retourne et ses deux cartes.
        let cut = CLASSIC_DEFENSE_CAPOT.split_once("tc/").unwrap().0;
        let taken = read(&format!("{cut}tc")).unwrap();
        assert_eq!(taken.phase, Phase::Playing);
        assert_eq!(taken.hands[0], [0, 1, 2, 8, 9, 16, 17, 18].iter().fold(0, |h, &c| h | card_to_bit(c)));
    }

    #[test]
    fn malformed_or_illegal_records_are_refused() {
        // Nord a les piques, Est les cœurs, Sud les carreaux, Ouest les trèfles ; Nord donne,
        // Est parle et entame.
        let legacy = "cfn2 upstream_legacy N:AKQJT987.../.AKQJT987../..AKQJT987./...AKQJT987 -";
        for good in ["-", "80s", "80s,p,p,p/Ah", "80s,p/p,p,Ah"] {
            assert!(DealRecord::from_cfn2(&format!("{legacy} {good}")).is_ok(), "{good}");
        }
        for (actions, why) in [
            ("80s,p,p,p/Ad", "carte d'un autre"),
            ("80s,p,p,p/As", "carte absente de la main"),
            ("70s", "enchère sous 80"),
            ("080s", "zéro de tête"),
            ("85s", "pas un multiple de 10"),
            ("80a", "tout-atout hors profil"),
            ("500s", "générale hors profil"),
            ("t", "prise hors classique"),
            ("p,p,p,p,p", "donne finie"),
            ("80s,p,p,p/!-", "déclaration sans annonces"),
            ("80s,,p", "jeton vide"),
            ("80s,p,p,p/Ahh", "carte illisible"),
        ] {
            let bad = format!("{legacy} {actions}");
            assert!(DealRecord::from_cfn2(&bad).is_err(), "{why} : {bad}");
        }
        for (bad, why) in [
            (format!("{} -", legacy.replace("N:", "X:")), "donneur"),
            (format!("{} -", legacy.replacen("AKQJT987", "AKQJT98", 1)), "sept cartes"),
            (format!("{} -", legacy.replace(" -", " 7s:8s")), "retourne hors classique"),
            (format!("{} -", legacy.replace("cfn2 ", "cfn3 ")), "version"),
            (legacy.to_string(), "quatre sections"),
            (CLASSIC_DEFENSE_CAPOT.replace(" 7d:8d9d8c9cJcJdQdKdKcTcAc ", " - "), "retourne manquante"),
            (CLASSIC_DEFENSE_CAPOT.replace("7d:8d9d", "7d:7d9d"), "carte en double"),
            (CLASSIC_DEFENSE_CAPOT.replace("!3Ac", "!3Kc"), "annonce qu'Ouest n'a pas"),
            (CLASSIC_DEFENSE_CAPOT.replace("!39s", "!38s"), "suite mal décrite (7 8 9 finit au 9)"),
            (CLASSIC_DEFENSE_CAPOT.replace("!39s", "!3"), "déclaration illisible"),
        ] {
            assert!(DealRecord::from_cfn2(&bad).is_err(), "{why} : {bad}");
        }
        assert!(read("cfn2x").is_err());
        // Une action refusée ne change rien.
        let mut record = DealRecord::from_cfn2(&format!("{legacy} 80s")).unwrap();
        let before = record.clone();
        assert!(record.push(BidAction::Points { value: 8, mode: BidMode::Suit(1) }.index().unwrap()).is_err());
        assert!(record.push(200).is_err(), "hors du schéma");
        assert_eq!(record, before);
        // Un état en cours de donne n'est pas un début de donne.
        assert!(DealRecord::from_start(record.state()).is_err());
    }
}
