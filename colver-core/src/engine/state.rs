use crate::card::*;
use crate::ruleset::RulesetId;

/// Phase of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Bidding = 0,
    Playing = 1,
    Done = 2,
    /// Belote classique (CLA-01) : cinq cartes chacun, une retourne publique, et deux tours
    /// de prise ou de passe (`classic`). Suivie de la donne complémentaire et du jeu.
    Taking = 3,
}

/// Contract information.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Contract {
    /// 0-3 = suit (Spades/Hearts/Diamonds/Clubs), [`TRUMP_ALL`] = tout-atout,
    /// [`TRUMP_NONE`] = sans-atout (tes règles, TRU-01)
    pub trump: u8,
    /// Encoded value: 0-8 → 80..160 (step 10), 25 = capot (250 points), 50 = générale
    /// (500 points, tes règles seulement : `bidding::GENERALE_VALUE`)
    /// Stored as the actual bid index for simplicity: 80,90,...,160,250
    /// We store raw value / 10 so it fits in u8: 8,9,...,16, 25
    pub value: u8,
    /// 0 = North-South, 1 = East-West
    pub team: u8,
    /// 0 = normal, 1 = contré, 2 = surcontré
    pub coinche: u8,
}

impl Default for Contract {
    fn default() -> Self {
        Contract {
            trump: 0,
            value: 0,
            team: 0,
            coinche: 0,
        }
    }
}

/// `Contract::trump` d'un contrat tout-atout.
pub const TRUMP_ALL: u8 = 4;
/// `Contract::trump` d'un contrat sans-atout.
pub const TRUMP_NONE: u8 = 5;

impl Contract {
    #[inline]
    pub fn contract_type(&self) -> ContractType {
        match self.trump {
            TRUMP_ALL => ContractType::AllTrump,
            TRUMP_NONE => ContractType::NoTrump,
            t => {
                debug_assert!(t < 4);
                ContractType::Color(Suit::from_u8(t))
            }
        }
    }

    /// The actual point value of the contract (80-160 or 250 for capot).
    #[inline]
    pub fn point_value(&self) -> u16 {
        (self.value as u16) * 10
    }

    #[inline]
    pub fn is_capot(&self) -> bool {
        self.value == 25
    }

    /// Générale annoncée : le preneur (`GameState::last_bidder`) doit faire seul les
    /// huit plis.
    #[inline]
    pub fn is_generale(&self) -> bool {
        self.value == crate::bidding::GENERALE_VALUE
    }

    #[inline]
    pub fn trump_suit(&self) -> Suit {
        debug_assert!(self.trump < 4);
        Suit::from_u8(self.trump)
    }
}

/// Full game state. Designed to be Copy and small for fast MCTS cloning.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct GameState {
    // ---- Hands: 16 bytes ----
    /// Each player's remaining cards as bitmask. Players: 0=N, 1=E, 2=S, 3=W.
    pub hands: [CardSet; 4],

    // ---- Trick state: 6 bytes ----
    /// Cards played in the current trick (card index, EMPTY=0xFF if not played yet).
    pub current_trick: [Card; 4],
    /// Seat that led the current trick.
    pub trick_lead: u8,
    /// Number of cards played in the current trick (0-4).
    pub trick_count: u8,

    // ---- Contract: 4 bytes ----
    pub contract: Contract,

    // ---- Accumulation: 4 bytes ----
    /// Trick points per team so far. Max 162, fits u8.
    pub points: [u8; 2],
    /// Number of tricks won per team (0-8).
    pub tricks_won: [u8; 2],

    // ---- Bidding state: 5 bytes ----
    /// Highest bid value so far (0 if no bid). Encoded as value/10.
    pub last_bid_value: u8,
    /// Atout de l'enchère la plus haute : 0–3, ou [`TRUMP_ALL`] / [`TRUMP_NONE`] sous tes
    /// règles (TRU-04). Les enchérisseurs du moteur le lisent encore comme une couleur.
    pub last_bid_suit: u8,
    /// Seat that made the highest bid.
    pub last_bidder: u8,
    /// Consecutive passes since last bid or coinche/surcoinche.
    pub consecutive_passes: u8,
    /// 0=none, 1=coinched, 2=surcoinched
    pub coinche_state: u8,

    // ---- Tracking: 8 bytes (with padding) ----
    pub current_player: u8,
    pub phase: Phase,
    pub dealer: u8,
    /// Règles de la donne (RUL-01) : identifiant d'un octet vers la table statique
    /// de `ruleset`. Il occupe l'ancien octet de remplissage, qui valait 0 :
    /// `upstream_legacy` vaut 0, donc l'état historique est inchangé octet pour octet.
    pub ruleset: RulesetId,
    /// Bitmask of all cards played this deal.
    pub played_cards: CardSet,

    // ---- Void tracking: 4 bytes ----
    /// Per player: bit i = known void in suit i.
    pub voids: [u8; 4],

    // ---- Belote tracking: 4 bytes ----
    /// Per team: 0=none, 1=belote declared, 2=rebelote declared (complete).
    pub belote: [u8; 2],
    /// Per team: which player (0-3) declared belote (valid when belote[team] >= 1).
    pub belote_player: [u8; 2],

    // ---- Trick history: 32 bytes ----
    /// Completed tricks stored by seat index (like current_trick).
    /// trick_history[i] contains the cards for the (i+1)-th completed trick.
    pub trick_history: [[Card; 4]; 8],

    // ---- Trick winners: 2 bytes (RUL-04) ----
    /// Gagnant de chaque pli terminé : 2 bits par pli, le pli `i` aux bits `2i` et
    /// `2i + 1`, valeur = siège. Seuls les `tricks_won[0] + tricks_won[1]` premiers
    /// plis sont significatifs (voir [`GameState::trick_winner_at`]).
    pub trick_winners: u16,

    // ---- Belotes du tout-atout : 2 bytes (TRU-03) ----
    /// Une belote par couleur en TA : 4 bits par couleur `s`, aux bits `4s` à `4s + 3` —
    /// statut aux deux bits bas (0 rien, 1 belote, 2 rebelote), siège aux deux bits
    /// hauts. Ne se lit qu'en TA, par [`GameState::belote_in_suit`] ; vaut 0 ailleurs.
    /// Il occupe les deux octets de remplissage de fin (décalage 86) : la taille reste 88.
    pub all_trump_belotes: u16,

    // ---- Annonces : 4 bytes (ANN-03) ----
    /// Déclaration de chaque siège au premier pli, puis son sort après la résolution : un
    /// octet par siège, à lire par [`GameState::declaration`] (codage dans `announce`).
    /// Vaut 0 (rien de déclaré) hors profil à annonces. Ajouté à la fin (décalage 88) : la
    /// taille passe de 88 à 92 octets, aucun champ existant ne bouge.
    pub declarations: [u8; 4],

    // ---- Retourne de la classique : 4 bytes (CLA-01) ----
    /// Belote classique seulement, 0 ailleurs : la retourne et l'ordre des onze cartes
    /// restantes, à lire par [`GameState::turned_card`] (codage dans `classic`). Ajouté à
    /// la fin (décalage 92) : la taille passe de 92 à 96 octets, le maximum permis.
    pub turn_up: u32,
}

// Ensure we're small enough for fast copies.
const _: () = assert!(core::mem::size_of::<GameState>() <= 96);

impl GameState {
    /// Create a new game state with dealt hands.
    pub fn new(dealer: u8, hands: [CardSet; 4]) -> Self {
        // First bidder is to the right of the dealer (dealer+1 mod 4).
        let first_bidder = (dealer + 1) % 4;
        GameState {
            hands,
            current_trick: [EMPTY; 4],
            trick_lead: 0,
            trick_count: 0,
            contract: Contract::default(),
            points: [0; 2],
            tricks_won: [0; 2],
            last_bid_value: 0,
            last_bid_suit: 0,
            last_bidder: 0,
            consecutive_passes: 0,
            coinche_state: 0,
            current_player: first_bidder,
            phase: Phase::Bidding,
            dealer,
            ruleset: RulesetId::UPSTREAM_LEGACY,
            played_cards: 0,
            voids: [0; 4],
            belote: [0; 2],
            belote_player: [0; 2],
            trick_history: [[EMPTY; 4]; 8],
            trick_winners: 0,
            all_trump_belotes: 0,
            declarations: [0; 4],
            turn_up: 0,
        }
    }

    /// Deal random hands.
    #[cfg(feature = "rand")]
    pub fn deal_random(dealer: u8, rng: &mut impl rand::Rng) -> Self {
        use rand::seq::SliceRandom;
        let mut cards: [u8; 32] = core::array::from_fn(|i| i as u8);
        cards.shuffle(rng);
        let mut hands = [0u32; 4];
        for (i, &card) in cards.iter().enumerate() {
            hands[i / 8] |= card_to_bit(card);
        }
        Self::new(dealer, hands)
    }

    #[inline(always)]
    pub fn is_terminal(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Create a playing-phase state for double-dummy solving.
    /// Contract is a dummy 80 in the given trump suit, taker NS.
    /// First player = (dealer + 1) % 4.
    pub fn setup_dd(dealer: u8, hands: [CardSet; 4], trump: u8) -> Self {
        let first = (dealer + 1) % 4;
        GameState {
            hands,
            current_trick: [EMPTY; 4],
            trick_lead: first,
            trick_count: 0,
            contract: Contract {
                trump,
                value: 8, // 80 points — irrelevant for solver
                team: 0,  // NS taker — irrelevant for solver
                coinche: 0,
            },
            points: [0; 2],
            tricks_won: [0; 2],
            last_bid_value: 0,
            last_bid_suit: 0,
            last_bidder: 0,
            consecutive_passes: 0,
            coinche_state: 0,
            current_player: first,
            phase: Phase::Playing,
            dealer,
            ruleset: RulesetId::UPSTREAM_LEGACY,
            played_cards: 0,
            voids: [0; 4],
            belote: [0; 2],
            belote_player: [0; 2],
            trick_history: [[EMPTY; 4]; 8],
            trick_winners: 0,
            all_trump_belotes: 0,
            declarations: [0; 4],
            turn_up: 0,
        }
    }

    #[inline(always)]
    pub fn current_player(&self) -> u8 {
        self.current_player
    }

    /// Team index for a player: 0=NS (players 0,2), 1=EW (players 1,3).
    #[inline(always)]
    pub fn player_team(player: u8) -> u8 {
        player & 1
    }

    /// Partner seat for a player.
    #[inline(always)]
    pub fn partner(player: u8) -> u8 {
        player ^ 2
    }

    /// Meneur du premier pli : le joueur après le donneur, sauf en générale, où le
    /// déclarant entame (ARB-07). Ne se lit qu'une fois le contrat fixé.
    #[inline]
    pub fn first_trick_leader(&self) -> u8 {
        if self.contract.is_generale() {
            self.last_bidder
        } else {
            (self.dealer + 1) % 4
        }
    }

    /// Gagnant du pli `i` (0 à 7), ou `None` s'il n'est pas encore terminé.
    #[inline]
    pub fn trick_winner_at(&self, i: usize) -> Option<u8> {
        let played = (self.tricks_won[0] + self.tricks_won[1]) as usize;
        (i < played.min(8)).then(|| ((self.trick_winners >> (2 * i)) & 3) as u8)
    }

    /// Belote dans la couleur `suit` : `(statut, siège)`, statut 0 rien, 1 belote
    /// (première carte de la paire posée), 2 rebelote ; le siège ne compte que si le
    /// statut est au moins 1, sinon `(0, 0)`.
    ///
    /// Atout couleur : seule la couleur d'atout a une belote (champs `belote` et
    /// `belote_player`). TA : une par couleur (`all_trump_belotes`). SA : aucune.
    #[inline]
    pub fn belote_in_suit(&self, suit: u8) -> (u8, u8) {
        let trump = self.contract.trump;
        if trump == TRUMP_ALL {
            let bits = (self.all_trump_belotes >> (4 * suit)) & 0xF;
            return ((bits & 3) as u8, (bits >> 2) as u8);
        }
        if trump == suit {
            for team in 0..2 {
                if self.belote[team] >= 1 {
                    return (self.belote[team], self.belote_player[team]);
                }
            }
        }
        (0, 0)
    }

    /// Note la belote d'une couleur en TA (voir [`GameState::belote_in_suit`]).
    #[inline]
    pub(crate) fn set_all_trump_belote(&mut self, suit: u8, status: u8, seat: u8) {
        let shift = 4 * suit;
        self.all_trump_belotes &= !(0xF << shift);
        self.all_trump_belotes |= u16::from(status | seat << 2) << shift;
    }

    /// Nombre de plis terminés gagnés par chaque joueur.
    pub fn tricks_by_player(&self) -> [u8; 4] {
        let mut counts = [0u8; 4];
        for i in 0..8 {
            if let Some(seat) = self.trick_winner_at(i) {
                counts[seat as usize] += 1;
            }
        }
        counts
    }
}

impl core::fmt::Debug for GameState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "GameState {{ phase={:?}, player={}, dealer={}, ",
            self.phase, self.current_player, self.dealer
        )?;
        if self.phase != Phase::Bidding {
            write!(
                f,
                "contract={{trump={}, val={}, team={}, coinche={}}}, ",
                self.contract.trump,
                self.contract.point_value(),
                self.contract.team,
                self.contract.coinche
            )?;
        }
        for i in 0..4 {
            write!(f, "P{}: [{}] ", i, cardset_str(self.hands[i]))?;
        }
        write!(
            f,
            "pts=[{},{}] tricks=[{},{}]",
            self.points[0], self.points[1], self.tricks_won[0], self.tricks_won[1]
        )?;
        write!(f, " }}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_state_size() {
        assert!(
            core::mem::size_of::<GameState>() <= 96,
            "GameState is {} bytes, must be <= 96",
            core::mem::size_of::<GameState>()
        );
    }

    /// L'identifiant de règles occupe l'ancien octet de remplissage (décalage 38),
    /// à 0 pour `upstream_legacy` : les octets bruts de `colver-py`
    /// (`get_state_bytes`/`set_state_bytes`) gardent leur disposition et leur valeur.
    ///
    /// RUL-04 ajoute les gagnants de plis **à la fin** (décalage 84) : la taille passe
    /// de 84 à 88 octets (alignement sur 4), aucun champ existant ne bouge. TRU-03 met
    /// les belotes du TA dans les deux octets de remplissage qui suivent (décalage 86).
    /// ANN-03 ajoute les déclarations d'annonces à la fin (décalage 88) : 92 octets.
    /// CLA-01 ajoute la retourne de la classique à la fin (décalage 92) : 96 octets.
    #[test]
    fn test_ruleset_id_takes_the_old_padding_byte() {
        assert_eq!(core::mem::size_of::<GameState>(), 96);
        assert_eq!(core::mem::offset_of!(GameState, ruleset), 38);
        assert_eq!(core::mem::offset_of!(GameState, played_cards), 40);
        assert_eq!(core::mem::offset_of!(GameState, trick_history), 52);
        assert_eq!(core::mem::offset_of!(GameState, trick_winners), 84);
        assert_eq!(core::mem::offset_of!(GameState, all_trump_belotes), 86);
        assert_eq!(core::mem::offset_of!(GameState, declarations), 88);
        assert_eq!(core::mem::offset_of!(GameState, turn_up), 92);
        let hands = [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000];
        for state in [GameState::new(2, hands), GameState::setup_dd(1, hands, 3)] {
            assert_eq!(state.ruleset, RulesetId::UPSTREAM_LEGACY);
            let bytes: &[u8] = unsafe {
                core::slice::from_raw_parts(
                    &state as *const GameState as *const u8,
                    core::mem::size_of::<GameState>(),
                )
            };
            assert_eq!(bytes[38], 0);
        }
    }

    #[test]
    fn test_state_is_copy() {
        fn assert_copy<T: Copy>() {}
        assert_copy::<GameState>();
    }

    #[test]
    fn test_new_state() {
        let hands = [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000];
        let state = GameState::new(0, hands);
        assert_eq!(state.phase, Phase::Bidding);
        assert_eq!(state.current_player, 1); // dealer+1
        assert_eq!(state.dealer, 0);
        assert_eq!(card_count(state.hands[0]), 8);
        assert_eq!(card_count(state.hands[1]), 8);
        assert_eq!(card_count(state.hands[2]), 8);
        assert_eq!(card_count(state.hands[3]), 8);
    }

    #[test]
    fn test_player_team() {
        assert_eq!(GameState::player_team(0), 0); // North = NS
        assert_eq!(GameState::player_team(1), 1); // East = EW
        assert_eq!(GameState::player_team(2), 0); // South = NS
        assert_eq!(GameState::player_team(3), 1); // West = EW
    }

    #[test]
    fn test_partner() {
        assert_eq!(GameState::partner(0), 2); // N <-> S
        assert_eq!(GameState::partner(1), 3); // E <-> W
        assert_eq!(GameState::partner(2), 0);
        assert_eq!(GameState::partner(3), 1);
    }

    #[test]
    fn test_contract_type() {
        let mut c = Contract::default();
        c.trump = 0;
        assert_eq!(c.contract_type(), ContractType::Color(Suit::Spades));
        c.trump = 1;
        assert_eq!(c.contract_type(), ContractType::Color(Suit::Hearts));
        c.trump = 2;
        assert_eq!(c.contract_type(), ContractType::Color(Suit::Diamonds));
        c.trump = 3;
        assert_eq!(c.contract_type(), ContractType::Color(Suit::Clubs));
    }

    #[test]
    #[cfg(feature = "rand")]
    fn test_deal_random() {
        let mut rng = rand::thread_rng();
        let state = GameState::deal_random(0, &mut rng);
        let all = state.hands[0] | state.hands[1] | state.hands[2] | state.hands[3];
        assert_eq!(all, ALL_CARDS);
        for i in 0..4 {
            assert_eq!(card_count(state.hands[i]), 8);
        }
        // No overlap
        for i in 0..4 {
            for j in (i + 1)..4 {
                assert_eq!(state.hands[i] & state.hands[j], 0);
            }
        }
    }
}
