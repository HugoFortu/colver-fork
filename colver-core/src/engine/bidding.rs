use crate::card::*;
use crate::ruleset::BiddingPolicy;
use crate::state::*;

/// Bidding action encoding:
///   Action 0:      PASS
///   Action 1-36:   BID = (value_idx * 4) + suit_idx + 1
///                  value_idx: 0..8 → 80,90,100,110,120,130,140,150,160
///                  suit_idx: 0..3  → Spades,Hearts,Diamonds,Clubs
///   Action 37-40:  CAPOT × 4 suits
///   Action 41:     COINCHE
///   Action 42:     SURCOINCHE
/// Total: 43 bidding actions (fits in u64 bitmask)
///
/// Sous tes règles (`BiddingPolicy::Coinche` et `Contree`, ticket BID-01), les actions
/// sont les mêmes ; seul l'après-coinche change (ARB-01, voir `apply_bid`). Le capot
/// reste codé 25 dans le contrat : sa valeur (250 ou 260) et les multiplicateurs sont
/// portés par la politique (`BiddingPolicy::capot_value`, `BiddingPolicy::multiplier`).

pub const BID_PASS: u8 = 0;
pub const BID_COINCHE: u8 = 41;
pub const BID_SURCOINCHE: u8 = 42;
pub const NUM_BID_ACTIONS: usize = 43;

/// Valeur codée d'une générale dans le contrat (C = 500, ARB-07), comme 25 pour le
/// capot. Elle n'a pas d'indice dans ce schéma (v1) : elle s'annonce par le schéma v2
/// (`bid_schema::apply_bid`, GEN-01).
pub const GENERALE_VALUE: u8 = 50;

/// Value indices map to actual bid values (×10).
pub const BID_VALUES: [u8; 10] = [8, 9, 10, 11, 12, 13, 14, 15, 16, 25];
// Index 0=80, 1=90, ..., 8=160, 9=capot(250)

/// Decode a bid action (1-40) into (value_encoded, suit_idx).
/// For actions 1-36: value_idx = (action-1)/4, suit_idx = (action-1)%4
/// For actions 37-40 (capot): value_idx = 9 (capot), suit_idx = action-37
#[inline]
pub fn decode_bid(action: u8) -> (u8, u8) {
    debug_assert!(action >= 1 && action <= 40);
    if action <= 36 {
        let idx = action - 1;
        let value_idx = idx / 4;
        let suit_idx = idx % 4;
        (BID_VALUES[value_idx as usize], suit_idx)
    } else {
        // 37-40: capot
        let suit_idx = action - 37;
        (25, suit_idx) // 25 = capot
    }
}

/// Encode a bid from (value_encoded, suit_idx) into action.
#[inline]
pub fn encode_bid(value: u8, suit_idx: u8) -> u8 {
    debug_assert!(suit_idx < 4);
    if value == 25 {
        37 + suit_idx
    } else {
        let value_idx = value - 8; // 8→0, 9→1, ..., 16→8
        value_idx * 4 + suit_idx + 1
    }
}

/// Compute legal bidding actions as a u64 bitmask.
pub fn legal_bids(state: &GameState) -> u64 {
    debug_assert_eq!(state.phase, Phase::Bidding);
    let mut mask: u64 = 0;

    // Pass is always legal
    mask |= 1 << BID_PASS;

    let player = state.current_player;
    let player_team = GameState::player_team(player);

    // If no bid has been made yet, or there is a bid:
    if state.last_bid_value > 0 {
        // There is an existing bid.
        let bidder_team = GameState::player_team(state.last_bidder);

        // Coinche: only if opponent made last bid and not already coinched
        if bidder_team != player_team && state.coinche_state == 0 {
            mask |= 1 << BID_COINCHE;
        }

        // Surcoinche: only if opponents coinched our team's bid
        if bidder_team == player_team && state.coinche_state == 1 {
            mask |= 1 << BID_SURCOINCHE;
        }

        // After a coinche, the contract is frozen: no more bids allowed.
        // Only surcoinche (by the coinched team) or pass.
        if state.coinche_state == 0 {
            // Can raise: must bid strictly higher than current bid.
            let current_val = state.last_bid_value;

            // Normal bids: all (value, suit) where value > current_val
            for vi in 0..9u8 {
                let val = BID_VALUES[vi as usize];
                if val > current_val {
                    for si in 0..4u8 {
                        let action = vi * 4 + si + 1;
                        mask |= 1 << action;
                    }
                }
            }
            // Capot: always available if not already bid capot
            if current_val < 25 {
                for si in 0..4u8 {
                    mask |= 1 << (37 + si);
                }
            }
        }
    } else {
        // No bid yet: any bid is legal
        for action in 1..=40u8 {
            mask |= 1 << action;
        }
    }

    mask
}

/// Process a bidding action and update the state.
/// Returns true if bidding is over.
pub fn apply_bid(state: &mut GameState, action: u8) {
    debug_assert_eq!(state.phase, Phase::Bidding);
    debug_assert!(action < NUM_BID_ACTIONS as u8);

    match action {
        BID_PASS => {
            state.consecutive_passes += 1;

            if state.last_bid_value == 0 {
                // No bid made yet
                if state.consecutive_passes >= 4 {
                    // 4 passes with no bid → deal is void
                    state.phase = Phase::Done;
                    return;
                }
            } else if state.coinche_state == 1 && answers_only_taking_team(state) {
                // ARB-01 (tes règles) : après la coinche, seuls le preneur et son
                // partenaire répondent, dans l'ordre horaire depuis le coincheur. Le
                // premier accepte : la parole saute le partenaire du coincheur. Le
                // second accepte : fin des enchères.
                if state.consecutive_passes >= 2 {
                    finalize_contract(state);
                } else {
                    state.current_player = (state.current_player + 2) % 4;
                }
                return;
            } else {
                // A bid exists
                if state.consecutive_passes >= 3 {
                    // 3 passes after a bid → bidding ends
                    finalize_contract(state);
                    return;
                }
            }
        }
        BID_COINCHE => {
            debug_assert_eq!(state.coinche_state, 0);
            state.coinche_state = 1;
            state.consecutive_passes = 0;
        }
        BID_SURCOINCHE => {
            debug_assert_eq!(state.coinche_state, 1);
            state.coinche_state = 2;
            // Surcoinche ends bidding immediately
            finalize_contract(state);
            return;
        }
        _ => {
            // Regular bid or capot
            let (value, suit_idx) = decode_bid(action);
            raise(state, value, suit_idx);
        }
    }

    // Advance to next player
    state.current_player = (state.current_player + 1) % 4;
}

/// Nouvelle enchère la plus haute du joueur actif : `value` codée (8–16, 25 pour le capot)
/// à l'atout `trump` (0–3, [`TRUMP_ALL`] ou [`TRUMP_NONE`]).
fn raise(state: &mut GameState, value: u8, trump: u8) {
    state.last_bid_value = value;
    state.last_bid_suit = trump;
    state.last_bidder = state.current_player;
    state.coinche_state = 0;
    state.consecutive_passes = 0;
}

/// Enchère à tout-atout ou sans-atout (TRU-04), chiffrée (`value` 8–16) ou capot (25),
/// par le joueur actif. Mêmes effets qu'une enchère à une couleur de [`apply_bid`] : la
/// surenchère se juge au montant seul, quel que soit le mode (BID-01). La légalité se
/// vérifie avant (`bid_schema::apply_bid`).
pub fn apply_all_or_no_trump_bid(state: &mut GameState, value: u8, trump: u8) {
    debug_assert_eq!(state.phase, Phase::Bidding);
    debug_assert!(trump == TRUMP_ALL || trump == TRUMP_NONE);
    raise(state, value, trump);
    state.current_player = (state.current_player + 1) % 4;
}

/// L'état permet-il d'annoncer une générale ? Comme une surenchère ordinaire : en phase
/// d'enchères, sans coinche en cours (ARB-01 : après une coinche, le camp preneur
/// accepte ou surcoinche), et au-dessus de tout contrat, capot compris. Le profil et le
/// moteur décident ensuite si la générale existe (`bid_schema::legal_bid_mask`).
pub fn generale_open(state: &GameState) -> bool {
    state.phase == Phase::Bidding && state.coinche_state == 0 && state.last_bid_value < GENERALE_VALUE
}

/// Annonce d'une générale par le joueur actif, à l'atout `trump` (une couleur, ou TA et
/// SA depuis TRU-04) : elle clôt aussitôt les enchères (ARB-11), ne peut être coinchée
/// (ARB-10), et son déclarant entame (ARB-07). La légalité se vérifie avant
/// (`bid_schema::apply_bid`).
pub fn apply_generale(state: &mut GameState, trump: u8) {
    debug_assert!(generale_open(state) && trump <= TRUMP_NONE);
    state.last_bid_value = GENERALE_VALUE;
    state.last_bid_suit = trump;
    state.last_bidder = state.current_player;
    state.coinche_state = 0;
    state.consecutive_passes = 0;
    finalize_contract(state);
}

/// Après une coinche, la parole ne revient-elle qu'au camp preneur (ARB-01) ?
/// Vrai sous tes règles, faux sous `upstream_legacy`, où les quatre joueurs
/// continuent jusqu'à trois passes.
fn answers_only_taking_team(state: &GameState) -> bool {
    let rules = state
        .ruleset
        .rules()
        .unwrap_or_else(|| panic!("règles de la donne inconnues (id {})", state.ruleset.as_u8()));
    matches!(rules.bidding, BiddingPolicy::Coinche | BiddingPolicy::Contree)
}

/// Finalize bidding: set contract and transition to playing phase.
fn finalize_contract(state: &mut GameState) {
    state.contract = Contract {
        trump: state.last_bid_suit,
        value: state.last_bid_value,
        team: GameState::player_team(state.last_bidder),
        coinche: state.coinche_state,
    };
    state.phase = Phase::Playing;
    // First player to lead is the one after the dealer — sauf en générale, où le
    // déclarant entame (ARB-07).
    state.trick_lead = if state.contract.is_generale() {
        state.last_bidder
    } else {
        (state.dealer + 1) % 4
    };
    state.current_player = state.trick_lead;
    state.trick_count = 0;
    state.current_trick = [EMPTY; 4];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_state() -> GameState {
        // Simple state with all hands dealt
        let hands = [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000];
        GameState::new(0, hands)
    }

    #[test]
    fn test_encode_decode_bid() {
        // 80 Spades
        let action = encode_bid(8, 0);
        assert_eq!(action, 1);
        let (v, s) = decode_bid(action);
        assert_eq!((v, s), (8, 0));

        // 100 Hearts
        let action = encode_bid(10, 1);
        let (v, s) = decode_bid(action);
        assert_eq!((v, s), (10, 1));

        // 160 Clubs
        let action = encode_bid(16, 3);
        assert_eq!(action, 36);
        let (v, s) = decode_bid(action);
        assert_eq!((v, s), (16, 3));

        // Capot Diamonds
        let action = encode_bid(25, 2);
        assert_eq!(action, 39);
        let (v, s) = decode_bid(action);
        assert_eq!((v, s), (25, 2));
    }

    #[test]
    fn test_legal_bids_initial() {
        let state = make_test_state();
        let legal = legal_bids(&state);

        // Pass is legal
        assert!(legal & 1 != 0);
        // All normal bids legal (1-40)
        for i in 1..=40u8 {
            assert!(legal & (1u64 << i) != 0, "Action {} should be legal", i);
        }
        // Coinche and surcoinche not legal (no bid yet)
        assert!(legal & (1u64 << BID_COINCHE) == 0);
        assert!(legal & (1u64 << BID_SURCOINCHE) == 0);
    }

    #[test]
    fn test_four_passes_void() {
        let mut state = make_test_state();
        // 4 passes → done
        for _ in 0..4 {
            assert_eq!(state.phase, Phase::Bidding);
            apply_bid(&mut state, BID_PASS);
        }
        assert_eq!(state.phase, Phase::Done);
    }

    #[test]
    fn test_bid_then_three_passes() {
        let mut state = make_test_state();
        // Player 1 bids 80 Spades
        apply_bid(&mut state, encode_bid(8, 0));
        assert_eq!(state.last_bid_value, 8);
        assert_eq!(state.last_bidder, 1);

        // 3 passes → contract set
        apply_bid(&mut state, BID_PASS);
        apply_bid(&mut state, BID_PASS);
        apply_bid(&mut state, BID_PASS);

        assert_eq!(state.phase, Phase::Playing);
        assert_eq!(state.contract.trump, 0); // Spades
        assert_eq!(state.contract.value, 8); // 80
        assert_eq!(state.contract.team, 1); // Player 1 = EW
    }

    #[test]
    fn test_coinche() {
        let mut state = make_test_state();
        // Player 1 (EW) bids 80 Spades
        apply_bid(&mut state, encode_bid(8, 0));
        // Player 2 (NS) can coinche
        let legal = legal_bids(&state);
        assert!(legal & (1u64 << BID_COINCHE) != 0);
        apply_bid(&mut state, BID_COINCHE);
        assert_eq!(state.coinche_state, 1);

        // Player 3 (EW, same team as bidder) can surcoinche
        let legal = legal_bids(&state);
        assert!(legal & (1u64 << BID_SURCOINCHE) != 0);
        assert!(legal & (1u64 << BID_COINCHE) == 0); // can't coinche again
    }

    #[test]
    fn test_surcoinche_ends_bidding() {
        let mut state = make_test_state();
        // Player 1 bids, Player 2 coinches, Player 3 surcoinches
        apply_bid(&mut state, encode_bid(8, 0)); // P1: 80 Spades
        apply_bid(&mut state, BID_COINCHE); // P2: coinche
        apply_bid(&mut state, BID_SURCOINCHE); // P3: surcoinche

        assert_eq!(state.phase, Phase::Playing);
        assert_eq!(state.contract.coinche, 2);
    }

    #[test]
    fn test_overbid_required() {
        let mut state = make_test_state();
        // Player 1 bids 100 Spades
        apply_bid(&mut state, encode_bid(10, 0));

        let legal = legal_bids(&state);
        // Bids at 80 and 90 should be illegal
        for vi in 0..2u8 {
            for si in 0..4u8 {
                let action = vi * 4 + si + 1;
                assert!(
                    legal & (1u64 << action) == 0,
                    "Action {} (val={}) should be illegal",
                    action,
                    BID_VALUES[vi as usize] * 10
                );
            }
        }
        // 100 should also be illegal (not strictly higher)
        for si in 0..4u8 {
            let action = 2 * 4 + si + 1; // value_idx=2 → value=100
            assert!(
                legal & (1u64 << action) == 0,
                "100 bid should be illegal"
            );
        }
        // 110+ should be legal
        for vi in 3..9u8 {
            for si in 0..4u8 {
                let action = vi * 4 + si + 1;
                assert!(
                    legal & (1u64 << action) != 0,
                    "Action {} (val={}) should be legal",
                    action,
                    BID_VALUES[vi as usize] * 10
                );
            }
        }
        // Capot should be legal
        for si in 0..4u8 {
            assert!(legal & (1u64 << (37 + si)) != 0);
        }
    }

    #[test]
    fn test_after_coinche_no_more_bids() {
        let mut state = make_test_state();
        apply_bid(&mut state, encode_bid(8, 0)); // P1 (EW): 80S
        apply_bid(&mut state, BID_COINCHE); // P2 (NS): coinche

        // P3 (EW, same team as bidder) can surcoinche or pass.
        // No more bids allowed (coinche freezes the contract).
        let legal = legal_bids(&state);
        assert!(legal & (1u64 << BID_PASS) != 0);
        assert!(legal & (1u64 << BID_SURCOINCHE) != 0);
        // Cannot overbid
        let action_90s = encode_bid(9, 0);
        assert!(legal & (1u64 << action_90s) == 0);
    }

    #[test]
    fn test_coinche_then_three_passes_ends() {
        let mut state = make_test_state();
        apply_bid(&mut state, encode_bid(8, 0)); // P1: 80S
        apply_bid(&mut state, BID_COINCHE); // P2: coinche
        // Now 3 passes end the bidding
        apply_bid(&mut state, BID_PASS); // P3
        apply_bid(&mut state, BID_PASS); // P0
        apply_bid(&mut state, BID_PASS); // P1

        assert_eq!(state.phase, Phase::Playing);
        assert_eq!(state.contract.coinche, 1);
        assert_eq!(state.contract.value, 8);
    }

    // ── BID-01 : enchères sous tes règles ──

    use crate::ruleset::{BiddingPolicy, Options, Profile, Ruleset, RulesetId};

    fn rules_of(profile: Profile) -> RulesetId {
        Ruleset::check(profile, Options::defaults(profile)).unwrap().id()
    }

    /// Joue une séquence d'enchères (donneur Ouest : Nord parle en premier) en
    /// vérifiant que chaque action est légale ; rend l'état et le joueur actif
    /// avant chaque action.
    fn script(ruleset: RulesetId, actions: &[u8]) -> (GameState, Vec<u8>) {
        let mut state = GameState::new(3, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
        state.ruleset = ruleset;
        let mut active = Vec::new();
        for &a in actions {
            assert_eq!(state.phase, Phase::Bidding, "enchères déjà finies avant {a}");
            assert!(legal_bids(&state) & (1 << a) != 0, "action {a} illégale pour {}", state.current_player);
            active.push(state.current_player);
            apply_bid(&mut state, a);
        }
        (state, active)
    }

    const N: u8 = 0;
    const E: u8 = 1;
    const S: u8 = 2;
    const W: u8 = 3;

    /// T04 : séquences scriptées → phase, contrat, multiplicateur, joueur actif à
    /// chaque pas. Celles où tes règles ne changent rien donnent le même résultat
    /// dans les trois profils.
    #[test]
    fn scripted_sequences_without_coinche_are_the_same_in_every_profile() {
        let p = BID_PASS;
        for profile in [Profile::UpstreamLegacy, Profile::HouseCoinche, Profile::HouseContree] {
            let r = rules_of(profile);
            // Quatre passes : donne annulée.
            let (s, active) = script(r, &[p, p, p, p]);
            assert_eq!((s.phase, s.contract.value), (Phase::Done, 0), "{profile}");
            assert_eq!(active, [N, E, S, W]);
            // Un contrat, puis trois passes ; l'entame est à gauche du donneur.
            let (s, active) = script(r, &[encode_bid(8, 0), p, p, p]);
            assert_eq!(s.phase, Phase::Playing);
            assert_eq!(s.contract, Contract { trump: 0, value: 8, team: 0, coinche: 0 });
            assert_eq!((active, s.current_player), (vec![N, E, S, W], N));
            // Surenchères : Nord reparle après l'enchère intermédiaire de Sud.
            let (s, active) = script(r, &[encode_bid(8, 0), p, encode_bid(9, 1), p, encode_bid(11, 2), p, p, p]);
            assert_eq!(s.contract, Contract { trump: 2, value: 11, team: 0, coinche: 0 }, "{profile}");
            assert_eq!(active, [N, E, S, W, N, E, S, W]);
            // Capot puis trois passes.
            let (s, _) = script(r, &[encode_bid(8, 0), encode_bid(25, 3), p, p, p]);
            assert_eq!((s.contract.value, s.contract.team, s.contract.trump), (25, 1, 3));
            // Coinche puis surcoinche immédiate du partenaire du preneur.
            let (s, active) = script(r, &[encode_bid(10, 1), BID_COINCHE, BID_SURCOINCHE]);
            assert_eq!(s.contract, Contract { trump: 1, value: 10, team: 0, coinche: 2 });
            assert_eq!(active, [N, E, S]);
        }
    }

    /// ARB-01 : après une coinche, seuls le preneur et son partenaire parlent, dans
    /// l'ordre horaire à partir du coincheur. Le partenaire du coincheur n'a pas de
    /// tour (le tour « fantôme » d'`upstream_legacy` disparaît).
    #[test]
    fn after_a_coinche_only_the_taking_team_answers() {
        let p = BID_PASS;
        // Nord prend, Est coinche.
        let legacy = rules_of(Profile::UpstreamLegacy);
        let (s, active) = script(legacy, &[encode_bid(8, 0), BID_COINCHE, p, p, p]);
        assert_eq!((s.phase, s.contract.coinche), (Phase::Playing, 1));
        assert_eq!(active, [N, E, S, W, N], "upstream_legacy : Ouest a un tour où il ne peut que passer");

        for profile in [Profile::HouseCoinche, Profile::HouseContree] {
            let r = rules_of(profile);
            // Sud accepte, Nord accepte : fin, Ouest n'a jamais parlé.
            let (s, active) = script(r, &[encode_bid(8, 0), BID_COINCHE, p, p]);
            assert_eq!((s.phase, s.contract.coinche, s.contract.team), (Phase::Playing, 1, 0), "{profile}");
            assert_eq!(active, [N, E, S, N]);
            assert_eq!(s.current_player, N, "l'entame reste à gauche du donneur");
            // Sud accepte, Nord surcoinche : fin immédiate.
            let (s, active) = script(r, &[encode_bid(8, 0), BID_COINCHE, p, BID_SURCOINCHE]);
            assert_eq!((s.phase, s.contract.coinche), (Phase::Playing, 2));
            assert_eq!(active, [N, E, S, N]);
            // Est prend, Sud coinche : Ouest puis Est répondent, Nord est sauté.
            let (s, active) = script(r, &[p, encode_bid(9, 2), BID_COINCHE, p, p]);
            assert_eq!((s.contract.team, s.contract.coinche), (1, 1));
            assert_eq!(active, [N, E, S, W, E]);
            // Ouest prend, Nord coinche : Est puis Ouest.
            let (s, active) = script(r, &[p, p, p, encode_bid(12, 0), BID_COINCHE, p, p]);
            assert_eq!((s.contract.team, s.contract.value, s.contract.coinche), (1, 12, 1));
            assert_eq!(active, [N, E, S, W, N, E, W]);
        }
    }

    /// Sur des séquences aléatoires : on ne surenchérit jamais sur sa propre enchère
    /// (quand le dernier enchérisseur reparle, aucune enchère n'est légale), les
    /// enchères finissent toujours, et sous tes règles le partenaire du coincheur ne
    /// parle jamais après la coinche.
    #[test]
    fn nobody_outbids_themselves_and_bidding_always_ends() {
        let mut seed = 0xB1D_0001u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let bids: u64 = ((1u64 << 41) - 1) & !1; // actions 1 à 40
        for profile in [Profile::UpstreamLegacy, Profile::HouseCoinche, Profile::HouseContree] {
            let r = rules_of(profile);
            let mut self_turns = 0;
            for _ in 0..5_000 {
                let mut state = GameState::new((next() % 4) as u8, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
                state.ruleset = r;
                let mut coincher: Option<u8> = None;
                let mut steps = 0;
                while state.phase == Phase::Bidding {
                    let legal = legal_bids(&state);
                    if state.last_bid_value > 0 && state.current_player == state.last_bidder {
                        assert_eq!(legal & bids, 0, "{profile} : surenchère sur soi-même");
                        self_turns += 1;
                    }
                    if let (Some(c), true) = (coincher, profile != Profile::UpstreamLegacy) {
                        assert_ne!(state.current_player, (c + 2) % 4, "{profile} : le partenaire du coincheur parle");
                    }
                    // Passer souvent, pour que les séquences finissent par des passes.
                    let a = if next() % 3 == 0 {
                        BID_PASS
                    } else {
                        let k = next() % legal.count_ones() as usize;
                        let mut m = legal;
                        for _ in 0..k {
                            m &= m - 1;
                        }
                        m.trailing_zeros() as u8
                    };
                    if a == BID_COINCHE {
                        coincher = Some(state.current_player);
                    }
                    apply_bid(&mut state, a);
                    steps += 1;
                    assert!(steps < 200, "{profile} : enchères sans fin");
                }
            }
            assert!(self_turns > 100, "{profile} : le cas « reparler » doit être exercé ({self_turns})");
        }
    }

    /// Multiplicateurs et valeur du capot portés par le profil.
    #[test]
    fn multipliers_and_capot_value_come_from_the_profile() {
        assert_eq!([0, 1, 2].map(|l| BiddingPolicy::Legacy.multiplier(l)), [Some(1), Some(2), Some(3)]);
        assert_eq!([0, 1, 2].map(|l| BiddingPolicy::Coinche.multiplier(l)), [Some(1), Some(2), Some(4)]);
        assert_eq!([0, 1, 2].map(|l| BiddingPolicy::Contree.multiplier(l)), [Some(1), Some(2), Some(4)]);
        assert_eq!([0, 1, 2].map(|l| BiddingPolicy::ClassicTake.multiplier(l)), [Some(1), None, None]);
        assert_eq!(BiddingPolicy::Legacy.multiplier(3), None);
        assert_eq!(BiddingPolicy::Legacy.capot_value(), 250);
        assert_eq!(BiddingPolicy::Coinche.capot_value(), 250);
        assert_eq!(BiddingPolicy::Contree.capot_value(), 260);

        // Le contrat de la donne en tient compte : capot à 260 en contrée.
        use crate::scoring::{ContractKind, DealOutcome};
        let p = BID_PASS;
        for (profile, value) in [(Profile::UpstreamLegacy, 250), (Profile::HouseCoinche, 250), (Profile::HouseContree, 260)] {
            let (mut s, _) = script(rules_of(profile), &[encode_bid(25, 0), p, p, p]);
            s.phase = Phase::Done;
            assert_eq!(DealOutcome::from_state(&s).contract.kind, ContractKind::Capot(value), "{profile}");
        }
    }
}
