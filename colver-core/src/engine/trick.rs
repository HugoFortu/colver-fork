use crate::card::*;
use crate::state::*;

/// Determine the winner of a completed trick.
/// Returns the seat index (0-3) of the winning player.
pub fn trick_winner(trick: &[Card; 4], lead: u8, contract: &Contract) -> u8 {
    if contract.trump >= TRUMP_ALL {
        return lead_suit_winner(trick, lead, contract.trump == TRUMP_ALL);
    }
    let trump_suit = contract.trump_suit();
    let lead_card = trick[lead as usize];
    let lead_suit = card_suit(lead_card);

    // First check if any trump was played
    let mut best_trump_seat: Option<u8> = None;
    let mut best_trump_strength: u8 = 0;

    let mut best_lead_seat = lead;
    let mut best_lead_rank = card_rank(lead_card);

    // Check lead card
    if lead_suit == trump_suit {
        best_trump_seat = Some(lead);
        best_trump_strength = TRUMP_STRENGTH[card_rank(lead_card) as usize];
    }

    for i in 1..4u8 {
        let seat = (lead + i) % 4;
        let card = trick[seat as usize];
        let suit = card_suit(card);

        if suit == trump_suit {
            let strength = TRUMP_STRENGTH[card_rank(card) as usize];
            if best_trump_seat.is_none() || strength > best_trump_strength {
                best_trump_strength = strength;
                best_trump_seat = Some(seat);
            }
        } else if suit == lead_suit {
            let rank = card_rank(card);
            if rank > best_lead_rank {
                best_lead_rank = rank;
                best_lead_seat = seat;
            }
        }
    }

    // Trump beats plain; highest trump wins; else highest in lead suit wins
    best_trump_seat.unwrap_or(best_lead_seat)
}

/// Tout-atout ou sans-atout : seule la couleur demandée peut gagner (house-rules §2).
/// Ordre de l'atout en tout-atout (V > 9 > A > 10 > R > D > 8 > 7), ordre ordinaire en
/// sans-atout (A > 10 > R > D > V > 9 > 8 > 7, celui des indices de rang).
fn lead_suit_winner(trick: &[Card; 4], lead: u8, all_trump: bool) -> u8 {
    let strength = |card: Card| {
        let rank = card_rank(card);
        if all_trump { TRUMP_STRENGTH[rank as usize] } else { rank }
    };
    let lead_suit = card_suit_u8(trick[lead as usize]);
    let mut best = lead;
    for i in 1..4u8 {
        let seat = (lead + i) % 4;
        let card = trick[seat as usize];
        if card_suit_u8(card) == lead_suit && strength(card) > strength(trick[best as usize]) {
            best = seat;
        }
    }
    best
}

/// Sum points of the 4 cards in a trick.
pub fn trick_points(trick: &[Card; 4], contract: &Contract) -> u8 {
    let ct = contract.contract_type();
    let mut total: u8 = 0;
    for &card in trick.iter() {
        total += card_points(card, ct);
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trick_winner_plain() {
        // Hearts trump, all play Spades (plain suit) — highest plain rank wins
        let contract = Contract {
            trump: 1, // Hearts
            value: 8,
            team: 0,
            coinche: 0,
        };

        // P0 leads 7S(0), P1 plays AS(7), P2 plays QS(4), P3 plays KS(5)
        let trick = [
            make_card(Suit::Spades, 0), // 7S
            make_card(Suit::Spades, 7), // AS
            make_card(Suit::Spades, 4), // QS
            make_card(Suit::Spades, 5), // KS
        ];
        assert_eq!(trick_winner(&trick, 0, &contract), 1); // AS wins
    }

    #[test]
    fn test_trick_winner_trump_cuts() {
        // Hearts trump, Spades led
        let contract = Contract {
            trump: 1, // Hearts
            value: 8,
            team: 0,
            coinche: 0,
        };

        // P0 leads AS(7), P1 plays 7H(8), P2 plays KS(5), P3 plays 10S(6)
        let trick = [
            make_card(Suit::Spades, 7),  // AS
            make_card(Suit::Hearts, 0),  // 7H (trump)
            make_card(Suit::Spades, 5),  // KS
            make_card(Suit::Spades, 6),  // 10S
        ];
        assert_eq!(trick_winner(&trick, 0, &contract), 1); // 7H (trump) beats AS
    }

    #[test]
    fn test_trick_winner_highest_trump() {
        // Hearts trump, Spades led
        let contract = Contract {
            trump: 1, // Hearts
            value: 8,
            team: 0,
            coinche: 0,
        };

        // P0 leads 7S, P1 plays 7H (trump), P2 plays JH (trump), P3 plays AH (trump)
        let trick = [
            make_card(Suit::Spades, 0),  // 7S
            make_card(Suit::Hearts, 0),  // 7H
            make_card(Suit::Hearts, 3),  // JH (strongest trump!)
            make_card(Suit::Hearts, 7),  // AH
        ];
        assert_eq!(trick_winner(&trick, 0, &contract), 2); // JH wins (J > A in trump)
    }

    #[test]
    fn test_trick_winner_non_lead_suit_loses() {
        // Hearts trump, Spades led — non-lead/non-trump cards lose
        let contract = Contract {
            trump: 1, // Hearts
            value: 8,
            team: 0,
            coinche: 0,
        };

        // P0 leads 7S, P1 plays AD (wrong suit, not trump), P2 plays 8S, P3 plays AC (wrong suit, not trump)
        let trick = [
            make_card(Suit::Spades, 0),   // 7S
            make_card(Suit::Diamonds, 7), // AD
            make_card(Suit::Spades, 1),   // 8S
            make_card(Suit::Clubs, 7),    // AC
        ];
        assert_eq!(trick_winner(&trick, 0, &contract), 2); // 8S wins (only lead suit counts, no trump played)
    }

    #[test]
    fn test_trick_points_color() {
        let contract = Contract {
            trump: 1, // Hearts
            value: 8,
            team: 0,
            coinche: 0,
        };

        // JH(20) + 9H(14) + AS(11) + 10S(10)
        let trick = [
            make_card(Suit::Hearts, 3),  // JH: 20 (trump)
            make_card(Suit::Hearts, 2),  // 9H: 14 (trump)
            make_card(Suit::Spades, 7),  // AS: 11 (plain)
            make_card(Suit::Spades, 6),  // 10S: 10 (plain)
        ];
        assert_eq!(trick_points(&trick, &contract), 55);
    }

    #[test]
    fn test_trick_winner_trump_led() {
        // Hearts trump, Hearts led
        let contract = Contract {
            trump: 1,
            value: 8,
            team: 0,
            coinche: 0,
        };

        // P2 leads 8H, P3 plays AH, P0 plays 9H, P1 plays 7H
        let trick = [
            make_card(Suit::Hearts, 2), // 9H (played by P0)
            make_card(Suit::Hearts, 0), // 7H (played by P1)
            make_card(Suit::Hearts, 1), // 8H (played by P2, lead)
            make_card(Suit::Hearts, 7), // AH (played by P3)
        ];
        // Trump order: J>9>A>10>K>Q>8>7
        // 9H (strength 6) > AH (strength 5) > 8H (strength 1) > 7H (strength 0)
        assert_eq!(trick_winner(&trick, 2, &contract), 0); // 9H (P0) wins
    }

    // ── TRU-01 : tout-atout et sans-atout ──

    fn mode(trump: u8) -> Contract {
        Contract { trump, value: 8, team: 0, coinche: 0 }
    }

    fn c(suit: Suit, rank: Rank) -> Card {
        make_card(suit, rank as u8)
    }

    /// T02 : ordre V > 9 > A > 10 en tout-atout, A > 10 > R > D > V en sans-atout ; une
    /// carte hors de la couleur demandée ne gagne jamais.
    #[test]
    fn all_trump_and_no_trump_winners() {
        use Rank::*;
        use Suit::*;
        let ta = mode(TRUMP_ALL);
        let sa = mode(TRUMP_NONE);
        // Nord entame le 7 ♠ ; 9 ♠, V ♠, A ♠.
        let trick = [c(Spades, Seven), c(Spades, Nine), c(Spades, Jack), c(Spades, Ace)];
        assert_eq!(trick_winner(&trick, 0, &ta), 2, "V > 9 > A en TA");
        assert_eq!(trick_winner(&trick, 0, &sa), 3, "A > V > 9 en SA");
        // Le valet de cœur, hors couleur, ne gagne pas en TA ; l'as de cœur pas en SA.
        let trick = [c(Spades, Eight), c(Hearts, Jack), c(Spades, Seven), c(Spades, Queen)];
        assert_eq!(trick_winner(&trick, 0, &ta), 3, "D ♠ > 8 ♠ > 7 ♠, V ♥ défaussé");
        let trick = [c(Spades, King), c(Hearts, Ace), c(Spades, Ten), c(Diamonds, Ace)];
        assert_eq!(trick_winner(&trick, 0, &sa), 2, "10 ♠ > R ♠, as hors couleur défaussés");
        // L'entame gagne quand personne ne fournit.
        let trick = [c(Clubs, Seven), c(Hearts, Jack), c(Spades, Ace), c(Diamonds, Nine)];
        assert_eq!(trick_winner(&trick, 0, &ta), 0);
        assert_eq!(trick_winner(&trick, 0, &sa), 0);
        // 10 > R dans les deux modes ; D > V en SA, V > D en TA.
        let trick = [c(Hearts, King), c(Hearts, Ten), c(Hearts, Queen), c(Hearts, Eight)];
        assert_eq!(trick_winner(&trick, 0, &ta), 1);
        assert_eq!(trick_winner(&trick, 0, &sa), 1);
        let trick = [c(Diamonds, Jack), c(Diamonds, Queen), c(Diamonds, Seven), c(Diamonds, Eight)];
        assert_eq!(trick_winner(&trick, 0, &ta), 0);
        assert_eq!(trick_winner(&trick, 0, &sa), 1);
        // Points : V, 9, A, 10 de pique = 14 + 9 + 6 + 5 en TA, 2 + 0 + 19 + 10 en SA.
        let trick = [c(Spades, Jack), c(Spades, Nine), c(Spades, Ace), c(Spades, Ten)];
        assert_eq!(trick_points(&trick, &ta), 34);
        assert_eq!(trick_points(&trick, &sa), 31);
    }

    /// 10 000 donnes par mode, jouées pli par pli (fournir si possible, sinon n'importe
    /// quelle carte) : 152 points de cartes + 10 de der = 162, et en TA/SA le pli va
    /// toujours à la plus forte carte de la couleur demandée.
    #[test]
    fn random_deals_total_162_in_every_mode() {
        let mut seed = 0x7A5Au64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        for trump in 0..6u8 {
            let contract = mode(trump);
            for _ in 0..10_000 {
                let mut deck: Vec<u8> = (0..32).collect();
                for k in (1..32).rev() {
                    deck.swap(k, next() % (k + 1));
                }
                let mut hands: [CardSet; 4] =
                    core::array::from_fn(|p| deck[p * 8..p * 8 + 8].iter().fold(0, |a, &c| a | 1 << c));
                let (mut lead, mut total) = (next() % 4, 0u16);
                for _ in 0..8 {
                    let mut trick = [EMPTY; 4];
                    for k in 0..4 {
                        let seat = (lead + k) % 4;
                        let follow = if k == 0 { 0 } else { hands[seat] & SUIT_MASK[card_suit_u8(trick[lead]) as usize] };
                        let pool = if follow != 0 { follow } else { hands[seat] };
                        let card = (0..32u8).filter(|&c| pool >> c & 1 == 1).nth(next() % pool.count_ones() as usize).unwrap();
                        hands[seat] &= !(1 << card);
                        trick[seat] = card;
                    }
                    let winner = trick_winner(&trick, lead as u8, &contract) as usize;
                    if trump >= 4 {
                        let suit = card_suit_u8(trick[lead]);
                        assert_eq!(card_suit_u8(trick[winner]), suit);
                        let strength = |c: Card| if trump == TRUMP_ALL { TRUMP_STRENGTH[card_rank(c) as usize] } else { card_rank(c) };
                        let best = (0..4).filter(|&s| card_suit_u8(trick[s]) == suit).max_by_key(|&s| strength(trick[s])).unwrap();
                        assert_eq!(winner, best);
                    }
                    total += u16::from(trick_points(&trick, &contract));
                    lead = winner;
                }
                assert_eq!(total + 10, 162, "mode {trump}");
            }
        }
    }
}
