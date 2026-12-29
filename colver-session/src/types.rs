//! Types lisibles du schéma de session.

use core::fmt;
use core::str::FromStr;

use serde::{Deserialize, Serialize};

/// Siège à la table. Sens horaire : nord, est, sud, ouest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Seat {
    North,
    East,
    South,
    West,
}

impl Seat {
    /// Les quatre sièges dans l'ordre du jeu (indices 0 à 3).
    pub const ALL: [Seat; 4] = [Seat::North, Seat::East, Seat::South, Seat::West];

    /// Indice du moteur : `0=N, 1=E, 2=S, 3=O`.
    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<Seat> {
        Seat::ALL.get(index as usize).copied()
    }

    /// Siège suivant dans le sens du jeu (à gauche).
    pub fn next(self) -> Seat {
        Seat::ALL[(self.index() as usize + 1) % 4]
    }

    pub fn partner(self) -> Seat {
        Seat::ALL[(self.index() as usize + 2) % 4]
    }

    pub fn team(self) -> Team {
        if self.index() % 2 == 0 {
            Team::Ns
        } else {
            Team::Ew
        }
    }
}

/// Équipe : nord-sud ou est-ouest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Team {
    Ns,
    Ew,
}

impl Team {
    pub const ALL: [Team; 2] = [Team::Ns, Team::Ew];

    /// Indice du moteur : `0` = nord-sud, `1` = est-ouest (`siège % 2`).
    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<Team> {
        Team::ALL.get(index as usize).copied()
    }

    pub fn opponent(self) -> Team {
        match self {
            Team::Ns => Team::Ew,
            Team::Ew => Team::Ns,
        }
    }
}

/// Couleur d'une carte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Suit {
    Spades,
    Hearts,
    Diamonds,
    Clubs,
}

impl Suit {
    /// Ordre du moteur : `0=♠ 1=♥ 2=♦ 3=♣`.
    pub const ALL: [Suit; 4] = [Suit::Spades, Suit::Hearts, Suit::Diamonds, Suit::Clubs];

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<Suit> {
        Suit::ALL.get(index as usize).copied()
    }

    /// Lettre utilisée dans le code d'une carte (`S`, `H`, `D`, `C`).
    pub fn letter(self) -> char {
        match self {
            Suit::Spades => 'S',
            Suit::Hearts => 'H',
            Suit::Diamonds => 'D',
            Suit::Clubs => 'C',
        }
    }

    fn from_letter(letter: &str) -> Option<Suit> {
        Suit::ALL.into_iter().find(|s| {
            let mut buf = [0u8; 4];
            s.letter().encode_utf8(&mut buf) == letter
        })
    }
}

/// Rang d'une carte, sérialisé par son code (`"7"` … `"10"`, `"J"`, `"Q"`, `"K"`, `"A"`),
/// celui du code d'une carte. Seul, il ne sert qu'aux annonces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Rank {
    Seven,
    Eight,
    Nine,
    Jack,
    Queen,
    King,
    Ten,
    Ace,
}

impl Rank {
    /// Ordre du moteur : `0=7 … 7=As` (ordre des plis hors atout).
    pub const ALL: [Rank; 8] = [
        Rank::Seven,
        Rank::Eight,
        Rank::Nine,
        Rank::Jack,
        Rank::Queen,
        Rank::King,
        Rank::Ten,
        Rank::Ace,
    ];

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<Rank> {
        Rank::ALL.get(index as usize).copied()
    }

    /// Code utilisé dans le code d'une carte (`7`, `8`, `9`, `10`, `J`, `Q`, `K`, `A`).
    pub fn code(self) -> &'static str {
        match self {
            Rank::Seven => "7",
            Rank::Eight => "8",
            Rank::Nine => "9",
            Rank::Jack => "J",
            Rank::Queen => "Q",
            Rank::King => "K",
            Rank::Ten => "10",
            Rank::Ace => "A",
        }
    }

    fn from_code(code: &str) -> Option<Rank> {
        Rank::ALL.into_iter().find(|r| r.code() == code)
    }
}

impl From<Rank> for String {
    fn from(rank: Rank) -> String {
        rank.code().to_string()
    }
}

impl TryFrom<String> for Rank {
    type Error = ParseCardError;

    fn try_from(s: String) -> Result<Rank, ParseCardError> {
        Rank::from_code(&s).ok_or(ParseCardError(s))
    }
}

/// Une carte, sérialisée par son code : rang puis lettre de couleur (`"JH"`,
/// `"10S"`, `"AC"`). Le code est strict : majuscules, sans espace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Card {
    pub suit: Suit,
    pub rank: Rank,
}

impl Card {
    pub fn new(rank: Rank, suit: Suit) -> Card {
        Card { suit, rank }
    }

    /// Les 32 cartes, dans l'ordre des indices du moteur (`couleur × 8 + rang`).
    pub fn all() -> impl Iterator<Item = Card> {
        Suit::ALL
            .into_iter()
            .flat_map(|suit| Rank::ALL.into_iter().map(move |rank| Card { suit, rank }))
    }
}

impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.rank.code(), self.suit.letter())
    }
}

/// Code de carte invalide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseCardError(pub String);

impl fmt::Display for ParseCardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid card code {:?}", self.0)
    }
}

impl std::error::Error for ParseCardError {}

impl FromStr for Card {
    type Err = ParseCardError;

    fn from_str(s: &str) -> Result<Card, ParseCardError> {
        let err = || ParseCardError(s.to_string());
        if !s.is_ascii() || s.len() < 2 {
            return Err(err());
        }
        let (rank, suit) = s.split_at(s.len() - 1);
        match (Rank::from_code(rank), Suit::from_letter(suit)) {
            (Some(rank), Some(suit)) => Ok(Card { suit, rank }),
            _ => Err(err()),
        }
    }
}

impl From<Card> for String {
    fn from(card: Card) -> String {
        card.to_string()
    }
}

impl TryFrom<String> for Card {
    type Error = ParseCardError;

    fn try_from(s: String) -> Result<Card, ParseCardError> {
        s.parse()
    }
}

/// Mode d'atout d'un contrat : une couleur, tout atout ou sans atout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trump {
    Spades,
    Hearts,
    Diamonds,
    Clubs,
    AllTrump,
    NoTrump,
}

impl Trump {
    pub const ALL: [Trump; 6] = [
        Trump::Spades,
        Trump::Hearts,
        Trump::Diamonds,
        Trump::Clubs,
        Trump::AllTrump,
        Trump::NoTrump,
    ];

    /// La couleur d'atout, ou `None` en tout atout et sans atout.
    pub fn suit(self) -> Option<Suit> {
        match self {
            Trump::Spades => Some(Suit::Spades),
            Trump::Hearts => Some(Suit::Hearts),
            Trump::Diamonds => Some(Suit::Diamonds),
            Trump::Clubs => Some(Suit::Clubs),
            Trump::AllTrump | Trump::NoTrump => None,
        }
    }
}

impl From<Suit> for Trump {
    fn from(suit: Suit) -> Trump {
        match suit {
            Suit::Spades => Trump::Spades,
            Suit::Hearts => Trump::Hearts,
            Suit::Diamonds => Trump::Diamonds,
            Suit::Clubs => Trump::Clubs,
        }
    }
}

/// Contrat annoncé par une enchère.
///
/// `{"kind":"points","value":100,"trump":"hearts"}`, `{"kind":"capot","trump":"spades"}`,
/// `{"kind":"generale","trump":"no_trump"}`. La légalité (montants admis, TA/SA,
/// générale) dépend du profil de règles, pas du schéma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Contract {
    /// Contrat chiffré ; `value` en points (80, 90, … 160).
    Points { value: u16, trump: Trump },
    /// Tous les plis par l'équipe du preneur.
    Capot { trump: Trump },
    /// Tous les plis par le preneur seul.
    Generale { trump: Trump },
    /// Prise de la belote classique (CLA-01) : un atout couleur, sans valeur annoncée.
    /// Contrat d'une donne seulement, jamais une enchère : `{"kind":"take","trump":"hearts"}`.
    Take { trump: Trump },
}

impl Contract {
    pub fn trump(self) -> Trump {
        match self {
            Contract::Points { trump, .. }
            | Contract::Capot { trump }
            | Contract::Generale { trump }
            | Contract::Take { trump } => trump,
        }
    }
}

/// Annonce (suite ou carré) : `{"kind":"run","suit":"hearts","length":3,"high":"K"}`, tierce
/// valet-dame-roi de cœur (`high` est la plus haute carte dans l'ordre naturel
/// 7 8 9 10 V D R A), et `{"kind":"square","rank":"J"}`, carré de valets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Announcement {
    /// Suite de `length` cartes (3 à 8) de `suit`, jusqu'à `high`.
    Run { suit: Suit, length: u8, high: Rank },
    /// Carré (jamais de 7 ni de 8).
    Square { rank: Rank },
}

/// Nature d'une annonce, seule chose dite à tous avant la résolution (ARB-15) :
/// `"tierce"`, `"cinquante"`, `"cent"` (suite de 5 à 8 cartes), `"carre"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Nature {
    Tierce,
    Cinquante,
    Cent,
    Carre,
}

impl Nature {
    pub const ALL: [Nature; 4] = [Nature::Tierce, Nature::Cinquante, Nature::Cent, Nature::Carre];
}

/// Action d'un joueur.
///
/// `{"type":"pass"}`, `{"type":"bid","contract":{…}}`, `{"type":"coinche"}`,
/// `{"type":"surcoinche"}`, `{"type":"play_card","card":"JH"}`,
/// `{"type":"announce","announcement":{…}}`, `{"type":"no_announcement"}`. La prise de la
/// belote classique s'ajoutera comme nouveau type d'action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Pass,
    Bid { contract: Contract },
    Coinche,
    Surcoinche,
    PlayCard { card: Card },
    /// Annonce au premier pli, avant sa première carte (ANN-03) : sa meilleure combinaison.
    Announce { announcement: Announcement },
    /// Pas d'annonce, au premier pli, avant sa première carte : rien à annoncer, ou
    /// renonciation (les deux se disent de la même façon, ARB-15).
    NoAnnouncement,
    /// Belote classique, premier tour : prendre la couleur de la retourne (CLA-01). Passer
    /// s'écrit `pass`, aux deux tours.
    Take,
    /// Belote classique, second tour : choisir l'atout, autre que la couleur de la retourne.
    ChooseTrump { trump: Suit },
}

impl Action {
    /// Parole des enchères (passe, enchère, coinche, surcoinche) ou de la prise classique
    /// (passe, prise, choix d'atout).
    pub fn is_bid(self) -> bool {
        matches!(
            self,
            Action::Pass | Action::Bid { .. } | Action::Coinche | Action::Surcoinche | Action::Take | Action::ChooseTrump { .. }
        )
    }

    /// Parole de la prise classique (CLA-01), passe exceptée.
    pub fn is_take(self) -> bool {
        matches!(self, Action::Take | Action::ChooseTrump { .. })
    }

    /// Déclaration d'annonce (annonce ou « pas d'annonce »).
    pub fn is_declaration(self) -> bool {
        matches!(self, Action::Announce { .. } | Action::NoAnnouncement)
    }
}

/// Phase de la partie vue par un joueur.
///
/// Coinche et contrée : `bidding` → `play` → `deal_over` → donne suivante ou
/// `match_over`. Belote classique : `take_round_1` → `take_round_2` si besoin → `play`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Bidding,
    #[serde(rename = "take_round_1")]
    TakeRound1,
    #[serde(rename = "take_round_2")]
    TakeRound2,
    Play,
    DealOver,
    MatchOver,
}

impl Phase {
    pub const ALL: [Phase; 6] = [
        Phase::Bidding,
        Phase::TakeRound1,
        Phase::TakeRound2,
        Phase::Play,
        Phase::DealOver,
        Phase::MatchOver,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seats_follow_engine_conventions() {
        for (i, seat) in Seat::ALL.into_iter().enumerate() {
            assert_eq!(seat.index() as usize, i);
            assert_eq!(Seat::from_index(i as u8), Some(seat));
            assert_eq!(seat.next().index() as usize, (i + 1) % 4);
            assert_eq!(seat.partner().index() as usize, (i + 2) % 4);
            assert_eq!(seat.team().index() as usize, i % 2);
        }
        assert_eq!(Seat::from_index(4), None);
        assert_eq!(Team::Ns.opponent(), Team::Ew);
        assert_eq!(Team::from_index(2), None);
    }

    #[test]
    fn card_codes_parse_and_print() {
        let jh = Card::new(Rank::Jack, Suit::Hearts);
        assert_eq!(jh.to_string(), "JH");
        assert_eq!("JH".parse::<Card>(), Ok(jh));
        assert_eq!("10S".parse::<Card>(), Ok(Card::new(Rank::Ten, Suit::Spades)));
        assert_eq!("7C".parse::<Card>(), Ok(Card::new(Rank::Seven, Suit::Clubs)));
        for bad in ["", "J", "H", "jh", "Jh", "JX", "1H", "11H", "TH", " JH", "JH ", "10", "AS1", "J♥"] {
            assert!(bad.parse::<Card>().is_err(), "{bad:?} ne doit pas être accepté");
        }
    }

    #[test]
    fn all_cards_are_distinct_and_in_engine_order() {
        let cards: Vec<Card> = Card::all().collect();
        assert_eq!(cards.len(), 32);
        for (i, card) in cards.iter().enumerate() {
            assert_eq!(card.suit.index() as usize, i / 8);
            assert_eq!(card.rank.index() as usize, i % 8);
            assert_eq!(card.to_string().parse::<Card>(), Ok(*card));
        }
        let mut codes: Vec<String> = cards.iter().map(Card::to_string).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), 32);
    }

    #[test]
    fn trump_suit_round_trip() {
        for suit in Suit::ALL {
            assert_eq!(Trump::from(suit).suit(), Some(suit));
        }
        assert_eq!(Trump::AllTrump.suit(), None);
        assert_eq!(Trump::NoTrump.suit(), None);
    }
}
