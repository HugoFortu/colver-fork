use crate::card::*;
use crate::state::*;
use crate::ruleset::LegalityPolicy;
use crate::trick::trick_winner;

/// Dix de der d'une donne sans capot : 152 points de cartes + 10 = 162.
pub const LAST_TRICK_BONUS: u8 = 10;
/// Dix de der d'un capot, compté par le moteur dans **tous** les profils (152 + 100 = 252).
/// Ce qu'un profil fait d'un capot se décide au score (`scoring::DealOutcome`), pas ici.
pub const CAPOT_LAST_TRICK_BONUS: u8 = 100;

/// Compute legal card plays as a CardSet bitmask.
///
/// Rules:
/// 1. Must follow lead suit if possible
/// 2. If can't follow:
///    a. If partner is winning ("master") → play anything, **without exception** — including a
///       trump lower than theirs when they cut and trump is all that is left (FFB contrée §2.3)
///    b. Else must trump if possible; must overtrump if possible
///    c. "Ne pisse pas": if can't overtrump, may discard instead of undertrumping
/// 3. When playing trump (following or cutting): must overtrump highest trump on table if possible
///
/// 2a used to carve out an exception forcing the overtrump; removed 2026-08-01, see `docs/RULES.md`.
///
/// Ces règles sont celles d'`upstream_legacy`. Sous tes règles (`LegalityPolicy::House`,
/// `house-rules.md` §4, ticket PLY-01), deux branches changent : 2c devient une
/// **sous-coupe obligatoire**, et en 2a celui qui choisit de couper doit **monter** sur le
/// plus haut atout du pli s'il le peut.
///
/// En tout-atout et sans-atout (TRU-02, §4) : voir [`legal_plays_all_or_no_trump`].
pub fn legal_plays(state: &GameState) -> CardSet {
    let hand = state.hands[state.current_player as usize];
    debug_assert!(hand != 0, "Player has no cards");

    // Leader plays anything
    if state.trick_count == 0 {
        return hand;
    }

    let lead_card = state.current_trick[state.trick_lead as usize];
    let lead_suit = card_suit(lead_card);
    if state.contract.trump >= TRUMP_ALL {
        return legal_plays_all_or_no_trump(hand, lead_suit, state);
    }
    let trump_suit = state.contract.trump_suit();

    legal_plays_color(hand, lead_suit, trump_suit, state)
}

/// Tout-atout : fournir et monter dans la couleur demandée si possible, partenaire
/// compris (ordre de l'atout, V > 9 > A > 10…). Sans-atout : fournir, sans obligation de
/// monter. Dans les deux modes, sans la couleur demandée, défausse libre : aucune couleur
/// ne coupe (`house-rules.md` §4).
fn legal_plays_all_or_no_trump(hand: CardSet, lead_suit: Suit, state: &GameState) -> CardSet {
    let in_lead = cards_in_suit(hand, lead_suit);
    if in_lead == 0 {
        return hand;
    }
    if state.contract.trump == TRUMP_ALL {
        if let Some(best) = best_trump_rank_on_trick(state, lead_suit) {
            let higher = overtrump_in_suit(in_lead, lead_suit, best);
            if higher != 0 {
                return higher;
            }
        }
    }
    in_lead
}

/// Color contract play logic.
fn legal_plays_color(
    hand: CardSet,
    lead_suit: Suit,
    trump_suit: Suit,
    state: &GameState,
) -> CardSet {
    let in_lead = cards_in_suit(hand, lead_suit);

    if lead_suit == trump_suit {
        // Trump was led
        if in_lead != 0 {
            // Must follow with trump; must overtrump
            let best_rank = best_trump_rank_on_trick(state, trump_suit);
            if let Some(br) = best_rank {
                let higher = overtrump_in_suit(in_lead, trump_suit, br);
                if higher != 0 {
                    return higher;
                }
            }
            // Can't overtrump → play any trump
            in_lead
        } else {
            // No trump in hand → discard anything
            hand
        }
    } else {
        // Non-trump suit was led
        if in_lead != 0 {
            // Must follow suit (no overtrump requirement for non-trump suits)
            return in_lead;
        }

        // Can't follow suit
        let in_trump = cards_in_suit(hand, trump_suit);

        if partner_is_master(state) {
            if legality(state) == LegalityPolicy::House {
                // PLAY-03 (tes règles) : défausse libre, mais qui coupe doit monter sur
                // le plus haut atout du pli s'il le peut ; sinon un atout inférieur reste
                // permis.
                if in_trump == 0 {
                    return hand;
                }
                let non_trump = hand & !SUIT_MASK[trump_suit as usize];
                let trumps = match best_trump_rank_on_trick(state, trump_suit) {
                    Some(br) => match overtrump_in_suit(in_trump, trump_suit, br) {
                        0 => in_trump,
                        higher => higher,
                    },
                    None => in_trump,
                };
                return non_trump | trumps;
            }
            // Partner holds the trick: no obligation at all, play anything — including a
            // trump *lower* than theirs when they cut and trump is all we have left.
            // FFB contrée §2.3: « il n'est pas obligatoire de couper. On peut se défausser
            // de n'importe quelle carte sans exception (y compris un atout inférieur au
            // sien). » Same wording in the 2016 belote rules; the 2015 contrée rules spell
            // the trump-only case out as « le seul cas de figure où il est permis de jouer
            // un atout inférieur ».
            //
            // Until 2026-08-01 this branch forced an overtrump in the trump-only case,
            // following the one FFB edition that drops the « n'est pas » — see
            // docs/rules-survey/matrices/jeu-de-la-carte.md.
            return hand;
        }

        if in_trump != 0 {
            // Must trump (must cut)
            // Check if we need to overtrump
            let best_trump_rank = best_trump_rank_on_trick(state, trump_suit);
            if let Some(br) = best_trump_rank {
                let higher = overtrump_in_suit(in_trump, trump_suit, br);
                if higher != 0 {
                    return higher;
                }
                // PLAY-02 (tes règles) : sous-coupe obligatoire.
                if legality(state) == LegalityPolicy::House {
                    return in_trump;
                }
                // "Ne pisse pas": can't overtrump opponent's trump
                // → can discard (non-trump) instead of undertrumping
                let non_trump = hand & !SUIT_MASK[trump_suit as usize];
                if non_trump != 0 {
                    return in_trump | non_trump;
                }
                // Only have trump → must undertrump
                return in_trump;
            }
            // No trump on table yet → must cut with any trump
            in_trump
        } else {
            // No trump in hand → discard anything
            hand
        }
    }
}

/// Politique de légalité des règles de la donne. Lue seulement dans les deux
/// branches où tes règles diffèrent d'`upstream_legacy` (couleur demandée absente).
#[inline]
pub(crate) fn legality(state: &GameState) -> LegalityPolicy {
    state
        .ruleset
        .rules()
        .unwrap_or_else(|| panic!("règles de la donne inconnues (id {})", state.ruleset.as_u8()))
        .legality
}

/// Find the highest trump strength rank currently on the trick for a given suit.
/// Returns None if no cards of that suit are on the trick.
pub(crate) fn best_trump_rank_on_trick(state: &GameState, suit: Suit) -> Option<u8> {
    let mut best: Option<u8> = None;
    let mut best_strength = 0u8;

    for i in 0..state.trick_count {
        let seat = (state.trick_lead + i) % 4;
        let card = state.current_trick[seat as usize];
        if card == EMPTY {
            continue;
        }
        if card_suit(card) == suit {
            let rank = card_rank(card);
            let strength = TRUMP_STRENGTH[rank as usize];
            if best.is_none() || strength > best_strength {
                best_strength = strength;
                best = Some(rank);
            }
        }
    }

    best
}

/// Tout-atout et sans-atout : siège qui mène le pli en cours (au moins une carte posée).
/// Seule la couleur demandée gagne, dans l'ordre de l'atout en TA, l'ordre naturel en SA.
pub(crate) fn lead_suit_leader(state: &GameState) -> u8 {
    debug_assert!(state.contract.trump >= TRUMP_ALL && state.trick_count > 0);
    let all_trump = state.contract.trump == TRUMP_ALL;
    let strength = |card: Card| {
        let rank = card_rank(card);
        if all_trump { TRUMP_STRENGTH[rank as usize] } else { rank }
    };
    let lead = state.trick_lead;
    let lead_suit = card_suit(state.current_trick[lead as usize]);
    let mut best = lead;
    for i in 1..state.trick_count {
        let seat = (lead + i) % 4;
        let card = state.current_trick[seat as usize];
        if card_suit(card) == lead_suit && strength(card) > strength(state.current_trick[best as usize]) {
            best = seat;
        }
    }
    best
}

/// Check if the current player's partner is currently winning the trick.
/// Atout couleur seulement : en TA/SA, voir [`lead_suit_leader`].
pub(crate) fn partner_is_master(state: &GameState) -> bool {
    if state.trick_count < 2 {
        return false; // Partner hasn't played yet (or only lead played)
    }

    let player = state.current_player;
    let partner = GameState::partner(player);

    // Build partial trick for winner computation
    // We need to determine who's winning among the cards played so far.
    let lead = state.trick_lead;
    let lead_card = state.current_trick[lead as usize];
    let lead_suit = card_suit(lead_card);
    let trump_suit = state.contract.trump_suit();

    let mut best_seat = lead;
    let mut has_trump = false;
    let mut best_trump_strength = 0u8;
    let mut best_lead_rank = 0u8;
    let mut best_lead_seat = lead;

    // Check lead
    if lead_suit == trump_suit {
        has_trump = true;
        best_trump_strength = TRUMP_STRENGTH[card_rank(lead_card) as usize];
        best_seat = lead;
    } else {
        best_lead_rank = card_rank(lead_card);
        best_lead_seat = lead;
    }

    for i in 1..state.trick_count {
        let seat = (lead + i) % 4;
        let card = state.current_trick[seat as usize];
        let suit = card_suit(card);

        if suit == trump_suit {
            let s = TRUMP_STRENGTH[card_rank(card) as usize];
            if !has_trump || s > best_trump_strength {
                best_trump_strength = s;
                best_seat = seat;
                has_trump = true;
            }
        } else if suit == lead_suit && !has_trump {
            let r = card_rank(card);
            if r > best_lead_rank {
                best_lead_rank = r;
                best_lead_seat = seat;
            }
        }
    }

    if !has_trump {
        best_seat = best_lead_seat;
    }

    best_seat == partner
}

/// Ce qu'un coup apprend à **tous** les joueurs sur la main de celui qui le joue, par la
/// seule légalité : information publique, jamais lue dans une main.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayDeduction {
    /// Couleurs dont le joueur n'a plus aucune carte (bit i = couleur i).
    pub voids: u8,
    /// Le joueur n'a aucun atout plus fort que celui de ce rang (plus haut atout du pli).
    pub trump_ceiling: Option<u8>,
    /// Tout-atout (TRU-07) : le joueur n'a, dans la couleur demandée, aucune carte plus forte
    /// (ordre de l'atout) que celle de ce rang, la plus forte du pli dans cette couleur.
    pub lead_ceiling: Option<u8>,
}

impl PlayDeduction {
    /// Rangs d'atout exclus par le plafond, au format de [`HIGHER_TRUMP_MASK`].
    pub fn absent_trump_ranks(&self) -> u8 {
        self.trump_ceiling.map_or(0, |r| HIGHER_TRUMP_MASK[r as usize])
    }

    /// Rangs de la couleur demandée exclus par `lead_ceiling`, au même format.
    pub fn absent_lead_ranks(&self) -> u8 {
        self.lead_ceiling.map_or(0, |r| HIGHER_TRUMP_MASK[r as usize])
    }
}

/// Déductions publiques du coup `card` joué par `state.current_player`, `state` étant l'état
/// **avant** le coup. Une seule source pour les deux légalités :
///
/// - les deux : couleur demandée non fournie → vide dans cette couleur ; atout plus faible
///   que le plus haut du pli quand monter était obligatoire → plafond ;
/// - `upstream_legacy` : défausse alors que le partenaire n'est pas maître → plus d'atout si
///   personne n'a coupé, sinon seulement un plafond (« ne pisse pas ») ; atout sous le
///   partenaire maître → rien (tout est permis) ;
/// - tes règles (PLAY-02, PLAY-03) : défausse alors que le partenaire n'est pas maître →
///   **plus d'atout** (sous-coupe obligatoire) ; atout plus faible que le plus haut du pli →
///   plafond, partenaire maître ou non (qui coupe doit monter s'il le peut).
///
/// Les copies historiques (`card_beliefs`, `belief_state`, `game_replay`) gardent leur propre
/// calcul sous `upstream_legacy`, identique à la branche legacy ci-dessous, et appellent
/// celle-ci sous tes règles.
pub fn play_deduction(state: &GameState, card: Card) -> PlayDeduction {
    let mut d = PlayDeduction::default();
    if state.trick_count == 0 {
        return d;
    }
    let lead_suit = card_suit(state.current_trick[state.trick_lead as usize]);
    if state.contract.trump >= TRUMP_ALL {
        // TA/SA (TRU-02, TRU-07) : défausser dit le vide dans la couleur demandée. En TA,
        // fournir sous la plus forte carte de cette couleur dit « rien de plus fort dans
        // cette couleur », puisqu'il fallait monter, partenaire compris. En SA, rien.
        if card_suit(card) != lead_suit {
            d.voids |= 1 << (lead_suit as u8);
        } else if state.contract.trump == TRUMP_ALL {
            d.lead_ceiling = best_trump_rank_on_trick(state, lead_suit)
                .filter(|&b| TRUMP_STRENGTH[card_rank(card) as usize] < TRUMP_STRENGTH[b as usize]);
        }
        return d;
    }
    let trump_suit = state.contract.trump_suit();
    let suit = card_suit(card);
    let best = best_trump_rank_on_trick(state, trump_suit);
    let under_best = |b: u8| TRUMP_STRENGTH[card_rank(card) as usize] < TRUMP_STRENGTH[b as usize];

    if suit == lead_suit {
        // Atout demandé : monter est obligatoire, partenaire maître ou non.
        if suit == trump_suit {
            d.trump_ceiling = best.filter(|&b| under_best(b));
        }
        return d;
    }
    d.voids |= 1 << (lead_suit as u8);
    let partner_master = partner_is_master(state);
    let house = legality(state) == LegalityPolicy::House;
    if suit != trump_suit {
        if !partner_master {
            match best {
                Some(b) if !house => d.trump_ceiling = Some(b),
                _ => d.voids |= 1 << (trump_suit as u8),
            }
        }
    } else if house || !partner_master {
        d.trump_ceiling = best.filter(|&b| under_best(b));
    }
    d
}

/// Get the subset of cards in `hand_in_suit` (which are all in `suit`) that
/// overtrump the given rank (using trump strength ordering).
#[inline]
pub(crate) fn overtrump_in_suit(hand_in_suit: CardSet, suit: Suit, best_rank: u8) -> CardSet {
    let higher_ranks = HIGHER_TRUMP_MASK[best_rank as usize];
    let shift = SUIT_SHIFT[suit as usize];
    let higher_mask = (higher_ranks as u32) << shift;
    hand_in_suit & higher_mask
}

/// Apply a card play action. The action is a card index (0-31).
pub fn apply_play(state: &mut GameState, card: Card) {
    let player = state.current_player;
    let bit = card_to_bit(card);

    debug_assert!(
        state.hands[player as usize] & bit != 0,
        "Player {} doesn't have card {}",
        player,
        card_name(card)
    );

    // Vides connus, calculés avant de poser la carte. Sous `upstream_legacy`, la seule
    // couleur demandée ; sous tes règles, tout ce que la légalité apprend aux autres
    // (`play_deduction`), dont l'atout de qui défausse sans sous-couper : toute
    // déterminisation qui lit `voids` respecte ainsi la sous-coupe obligatoire.
    if state.trick_count > 0 {
        let lead_suit = card_suit(state.current_trick[state.trick_lead as usize]);
        if card_suit(card) != lead_suit {
            state.voids[player as usize] |= if legality(state) == LegalityPolicy::House {
                play_deduction(state, card).voids
            } else {
                1 << (lead_suit as u8)
            };
        }
    }

    // Remove card from hand
    state.hands[player as usize] &= !bit;
    state.played_cards |= bit;

    // Place card in trick
    state.current_trick[player as usize] = card;
    state.trick_count += 1;

    // Check for belote/rebelote (Q+K of trump)
    check_belote(state, player, card);

    if state.trick_count == 4 {
        // Trick complete - resolve
        resolve_trick(state);
    } else {
        // Next player
        state.current_player = (player + 1) % 4;
    }
}

/// Resolve a completed trick.
fn resolve_trick(state: &mut GameState) {
    // Save trick to history before incrementing tricks_won
    let trick_idx = (state.tricks_won[0] + state.tricks_won[1]) as usize;
    state.trick_history[trick_idx] = state.current_trick;

    let winner = trick_winner(&state.current_trick, state.trick_lead, &state.contract);
    let team = GameState::player_team(winner) as usize;
    state.trick_winners |= u16::from(winner) << (2 * trick_idx);

    let pts = crate::trick::trick_points(&state.current_trick, &state.contract);
    state.points[team] += pts;
    state.tricks_won[team] += 1;

    // Annonces (ANN-03) : comparaison à la fin du premier pli. Rien à résoudre si personne
    // n'a déclaré, dont toujours hors profil à annonces.
    if trick_idx == 0 && state.declarations != [0; 4] {
        crate::announce::resolve(state);
    }

    // Check if this is the last trick (8 tricks total)
    let total_tricks = state.tricks_won[0] + state.tricks_won[1];
    if total_tricks == 8 {
        // "Dix de der": last trick bonus.
        // Normal: 10 points. Capot (8 tricks by one team): 100 points.
        if state.tricks_won[team] == 8 {
            state.points[team] += CAPOT_LAST_TRICK_BONUS; // capot dix de der
        } else {
            state.points[team] += LAST_TRICK_BONUS; // normal dix de der
        }
        state.phase = Phase::Done;
    } else {
        // Start new trick
        state.trick_lead = winner;
        state.current_player = winner;
        state.trick_count = 0;
        state.current_trick = [EMPTY; 4];
    }
}

/// Check and track belote (Q+K of trump suit).
/// Belote is only valid when the SAME player holds both Q and K of trump.
/// Note: the card has already been removed from the player's hand at this point.
fn check_belote(state: &mut GameState, player: u8, card: Card) {
    // Tout-atout : une belote par couleur (TRU-03). Sans-atout : aucune.
    if state.contract.trump >= TRUMP_ALL {
        if state.contract.trump == TRUMP_ALL {
            check_all_trump_belote(state, player, card);
        }
        return;
    }
    let trump_suit = state.contract.trump_suit();
    if card_suit(card) != trump_suit {
        return;
    }
    let rank = card_rank(card);
    if rank != 4 && rank != 5 {
        return; // Not Queen (4) or King (5)
    }
    let team = GameState::player_team(player) as usize;
    if state.belote[team] == 0 {
        // First Q or K of trump played — check if player still has the other card
        let other_rank = if rank == 4 { 5 } else { 4 }; // Q↔K
        let other_card = make_card(trump_suit, other_rank);
        let other_bit = card_to_bit(other_card);
        if state.hands[player as usize] & other_bit != 0 {
            // Player has both — declare belote
            state.belote[team] = 1;
            state.belote_player[team] = player;
        }
    } else if state.belote[team] == 1 && state.belote_player[team] == player {
        // Same player plays the second card — rebelote
        state.belote[team] = 2;
    }
}

/// Belote du tout-atout (§6, ARB-04) : Dame et Roi d'une même couleur chez un même
/// joueur, chaque couleur pour elle-même. La première carte posée annonce si le joueur
/// tient encore l'autre ; la seconde, posée par lui, complète.
fn check_all_trump_belote(state: &mut GameState, player: u8, card: Card) {
    let rank = card_rank(card);
    if rank != 4 && rank != 5 {
        return;
    }
    let suit = card_suit_u8(card);
    match state.belote_in_suit(suit) {
        (0, _) => {
            let other = card_to_bit(suit * 8 + (9 - rank)); // Dame ↔ Roi
            if state.hands[player as usize] & other != 0 {
                state.set_all_trump_belote(suit, 1, player);
            }
        }
        (1, holder) if holder == player => state.set_all_trump_belote(suit, 2, player),
        _ => {}
    }
}

/// Ce que l'annonce de belote apprend sur les mains cachées.
///
/// La belote **s'annonce** : on ne peut pas tenir Dame *et* Roi d'atout et poser
/// le premier des deux en silence. `check_belote` le fait pour les quatre sièges,
/// donc `state.belote` / `state.belote_player` sont de l'information **publique**,
/// au même titre qu'une coupe — et elle se lit dans les deux sens :
///
/// - **annonce** (`belote[t] == 1`) : l'annonceur détient forcément l'autre carte
///   de la paire, jusqu'à ce qu'il la joue (`belote[t] == 2`) ;
/// - **silence** (`belote[t] == 0` alors qu'un Roi ou une Dame d'atout est déjà
///   tombé) : celui qui l'a posée ne tenait pas l'autre à cet instant, et une main
///   ne fait que rétrécir — il ne l'aura donc **jamais**.
///
/// Le second cas est le plus fréquent des deux : il se déclenche à chaque Roi ou
/// Dame d'atout joué sans annonce, alors que le premier demande qu'un adversaire
/// ait la belote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BeloteFacts {
    /// `held[p]` : cartes que `p` détient forcément : l'autre moitié d'une belote
    /// annoncée, et les cartes encore en main d'une annonce révélée (ANN-05).
    pub held: [CardSet; 4],
    /// `banned[p]` : cartes que `p` ne peut pas détenir. Contient l'implication
    /// de `held` (une carte forcée chez `p` est interdite aux trois autres), pour
    /// qu'un consommateur qui ne regarde qu'un seul des deux champs reste correct.
    pub banned: [CardSet; 4],
}

impl BeloteFacts {
    /// Aucune déduction disponible — le cas courant tant que ni le Roi ni la Dame
    /// d'atout ne sont tombés.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.held == [0; 4] && self.banned == [0; 4]
    }

    /// Les quatre mains sont-elles compatibles avec ce qui a été annoncé ?
    /// Sert à filtrer un monde produit par un échantillonneur qui ne voit pas
    /// l'annonce (playgen), pas à valider le moteur.
    #[inline]
    pub fn allows(&self, hands: &[CardSet; 4]) -> bool {
        (0..4).all(|p| hands[p] & self.held[p] == self.held[p] && hands[p] & self.banned[p] == 0)
    }
}

/// Siège qui a joué `card` dans cette donne, s'il est déjà tombé.
///
/// `current_trick` et `trick_history` sont tous deux indexés par siège, donc la
/// recherche est directe.
fn seat_that_played(state: &GameState, card: Card) -> Option<u8> {
    for seat in 0..4u8 {
        if state.current_trick[seat as usize] == card {
            return Some(seat);
        }
    }
    let done = (state.tricks_won[0] + state.tricks_won[1]) as usize;
    for trick in state.trick_history.iter().take(done) {
        for seat in 0..4u8 {
            if trick[seat as usize] == card {
                return Some(seat);
            }
        }
    }
    None
}

/// Déductions publiques tirées de la belote à la position courante.
///
/// Rend des ensembles vides hors phase de jeu et tant qu'aucune des deux cartes
/// n'est tombée — c'est-à-dire dans la grande majorité des appels, d'où la sortie
/// anticipée avant tout parcours de l'historique.
/// Interrupteur d'ablation : `COLVER_NO_BELOTE_FACTS=1` fait comme si l'annonce
/// n'existait pas. Compilé hors du binaire sans la feature `belief_ablation` —
/// il n'existe que pour qu'un A/B tienne dans un seul binaire, la déduction
/// étant une règle du jeu et non un réglage.
#[cfg(feature = "belief_ablation")]
fn facts_disabled() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("COLVER_NO_BELOTE_FACTS").as_deref() == Ok("1"))
}

/// Étiquette de configuration, pour qu'un run dise ce qu'il a réellement fait.
pub fn belote_ablation_label() -> &'static str {
    #[cfg(feature = "belief_ablation")]
    if facts_disabled() {
        return "belote_facts=off";
    }
    "belote_facts=on"
}

///
/// Atout couleur : la paire Dame-Roi d'atout. Tout-atout : chaque couleur pour
/// elle-même (TRU-03). Sans-atout : rien à annoncer, donc rien à déduire.
pub fn belote_facts(state: &GameState) -> BeloteFacts {
    let mut facts = BeloteFacts::default();
    #[cfg(feature = "belief_ablation")]
    if facts_disabled() {
        return facts;
    }
    if state.phase == Phase::Bidding {
        return facts;
    }
    match state.contract.trump {
        TRUMP_ALL => {
            for suit in 0..4 {
                let (status, holder) = state.belote_in_suit(suit);
                let announcer = (status == 1).then_some(holder);
                pair_facts(state, suit, announcer.as_slice(), |_| status == 0, &mut facts);
            }
        }
        TRUMP_NONE => {}
        trump => {
            // Atout couleur : l'annonce se lit par camp (`belote`, `belote_player`).
            // Le camp à interroger pour le silence est celui du **poseur**, pas celui
            // qu'on itère : quand un camp a annoncé, l'autre voit lui aussi
            // `belote == 0` alors que la carte est justement chez l'annonceur.
            let mut announcers = [0u8; 2];
            let mut n = 0;
            for team in 0..2usize {
                if state.belote[team] == 1 {
                    announcers[n] = state.belote_player[team];
                    n += 1;
                }
            }
            let silent = |seat: u8| state.belote[GameState::player_team(seat) as usize] == 0;
            pair_facts(state, trump, &announcers[..n], silent, &mut facts);
        }
    }
    // Annonces révélées (ANN-05) : leurs cartes encore en main sont chez leur auteur.
    crate::announce::revealed_facts(state, &mut facts.held, &mut facts.banned);
    // Retourne de la classique (CLA-03) : chez le preneur tant qu'il ne l'a pas jouée.
    crate::classic::revealed_facts(state, &mut facts.held, &mut facts.banned);
    facts
}

/// Déductions de la paire Dame-Roi de `suit`, ajoutées à `facts`. `announcers` :
/// sièges qui ont annoncé la belote sans encore la compléter ; `silent(seat)` : `seat`
/// a posé une carte de la paire sans annoncer.
#[inline]
fn pair_facts(
    state: &GameState,
    suit: u8,
    announcers: &[u8],
    silent: impl Fn(u8) -> bool,
    facts: &mut BeloteFacts,
) {
    let queen = suit * 8 + 4;
    let king = suit * 8 + 5;
    let (qbit, kbit) = (card_to_bit(queen), card_to_bit(king));

    // Rien n'est annonçable tant qu'aucune des deux n'est jouée.
    if state.played_cards & (qbit | kbit) == 0 {
        return;
    }

    // Annonce faite, seconde carte encore en main : celle des deux qui n'est pas
    // tombée est chez l'annonceur, et nulle part ailleurs.
    for &holder in announcers {
        let holder = holder as usize;
        let other = if state.played_cards & qbit != 0 { kbit } else { qbit };
        facts.held[holder] |= other;
        for p in 0..4usize {
            if p != holder {
                facts.banned[p] |= other;
            }
        }
    }

    // Silence : qui a posé une des deux cartes sans annoncer n'avait pas l'autre.
    for (played_card, other_bit) in [(queen, kbit), (king, qbit)] {
        if state.played_cards & card_to_bit(played_card) == 0
            || state.played_cards & other_bit != 0
        {
            continue; // pas encore posée, ou l'autre est déjà tombée
        }
        if let Some(seat) = seat_that_played(state, played_card) {
            if silent(seat) {
                facts.banned[seat as usize] |= other_bit;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_playing_state(trump: u8, hands: [CardSet; 4]) -> GameState {
        let mut state = GameState::new(0, hands);
        state.phase = Phase::Playing;
        state.contract = Contract {
            trump,
            value: 8,
            team: 0,
            coinche: 0,
        };
        state.trick_lead = 1;
        state.current_player = 1;
        state
    }

    /// Atout = pique : Dame = 4, Roi = 5.
    const QS: Card = 4;
    const KS: Card = 5;

    fn cards(list: &[Card]) -> CardSet {
        list.iter().fold(0, |acc, &c| acc | card_to_bit(c))
    }

    // ── PLY-01 : légalité sous tes règles (atout couleur) ──

    /// Identifiant des règles `house_coinche` (options par défaut), profil pas encore
    /// accepté par `Ruleset::new`.
    fn house_coinche() -> crate::ruleset::RulesetId {
        use crate::ruleset::{Options, Profile, Ruleset};
        let r = Ruleset::check(Profile::HouseCoinche, Options::defaults(Profile::HouseCoinche)).unwrap();
        assert_eq!(r.rules().legality, crate::ruleset::LegalityPolicy::House);
        r.id()
    }

    /// Sud (2) doit jouer, après les cartes `trick` posées dans l'ordre depuis
    /// l'entame : trois cartes = Ouest, Nord (partenaire), Est ; une carte = Est.
    /// Atout pique.
    fn south_to_play(trick: &[Card], hand: &[Card]) -> GameState {
        let mut state = make_playing_state(0, [0, 0, cards(hand), 0]);
        let lead = ((6 - trick.len()) % 4) as u8;
        state.trick_lead = lead;
        for (i, &c) in trick.iter().enumerate() {
            state.current_trick[((lead as usize) + i) % 4] = c;
        }
        state.trick_count = trick.len() as u8;
        state.current_player = 2;
        state
    }

    /// Un cas de l'arbre de décision PLAY (§4) : le masque exact attendu sous
    /// `upstream_legacy` et sous tes règles.
    struct PlayCase {
        name: &'static str,
        trick: &'static [Card],
        hand: &'static [Card],
        legacy: &'static [Card],
        house: &'static [Card],
    }

    // Atout pique : 7♠ 0, 8♠ 1, 9♠ 2, V♠ 3, D♠ 4, R♠ 5, 10♠ 6, A♠ 7.
    // Cœur 8–15, carreau 16–23, trèfle 24–31 (7, 8, 9, V, D, R, 10, A).
    const PLAY_CASES: &[PlayCase] = &[
        PlayCase {
            name: "PLAY-01 atout demandé : monter si possible, partenaire compris",
            trick: &[1, 6, 0],     // Ouest 8♠, Nord 10♠ (partenaire maître), Est 7♠
            hand: &[3, 4, 12, 20], // V♠ D♠ D♥ D♦
            legacy: &[3],
            house: &[3],
        },
        PlayCase {
            name: "PLAY-01 atout demandé sans pouvoir monter : n'importe quel atout",
            trick: &[3],
            hand: &[0, 5, 12],
            legacy: &[0, 5],
            house: &[0, 5],
        },
        PlayCase {
            name: "PLAY-01 atout demandé, pas d'atout : défausse libre",
            trick: &[3],
            hand: &[12, 20, 28],
            legacy: &[12, 20, 28],
            house: &[12, 20, 28],
        },
        PlayCase {
            name: "PLAY-01 couleur demandée : fournir librement, sans obligation de monter",
            trick: &[15, 8, 9], // A♥ 7♥ 8♥
            hand: &[10, 13, 3, 20],
            legacy: &[10, 13],
            house: &[10, 13],
        },
        PlayCase {
            name: "PLAY-02 adversaire maître sans atout au pli : couper avec n'importe quel atout",
            trick: &[15, 8, 9], // Ouest A♥ maître
            hand: &[0, 5, 20, 28],
            legacy: &[0, 5],
            house: &[0, 5],
        },
        PlayCase {
            name: "PLAY-02 adversaire maître à l'atout : surcouper si possible",
            trick: &[8, 9, 5], // Est coupe du R♠
            hand: &[0, 6, 3, 20],
            legacy: &[6, 3],
            house: &[6, 3],
        },
        PlayCase {
            name: "PLAY-02 adversaire maître, surcoupe impossible : sous-couper obligatoirement",
            trick: &[8, 9, 3], // Est coupe du V♠
            hand: &[0, 5, 20, 28],
            legacy: &[0, 5, 20, 28], // « ne pisse pas » : défausse permise
            house: &[0, 5],
        },
        PlayCase {
            name: "PLAY-02 adversaire maître, que des atouts inférieurs : sous-couper",
            trick: &[8, 9, 3],
            hand: &[0, 5],
            legacy: &[0, 5],
            house: &[0, 5],
        },
        PlayCase {
            name: "PLAY-02 adversaire maître, pas d'atout : défausse libre",
            trick: &[8, 9, 3],
            hand: &[16, 20, 28],
            legacy: &[16, 20, 28],
            house: &[16, 20, 28],
        },
        PlayCase {
            name: "PLAY-03 partenaire maître sans atout au pli : défausse ou n'importe quel atout",
            trick: &[8, 15, 9], // Nord A♥ maître
            hand: &[0, 5, 20, 28],
            legacy: &[0, 5, 20, 28],
            house: &[0, 5, 20, 28],
        },
        PlayCase {
            name: "PLAY-03 partenaire maître à l'atout : défausse, ou couper en montant",
            trick: &[8, 4, 9], // Nord coupe de la D♠
            hand: &[0, 5, 3, 20, 28],
            legacy: &[0, 5, 3, 20, 28],
            house: &[5, 3, 20, 28], // le 7♠ sous la dame est interdit : on peut monter
        },
        PlayCase {
            name: "PLAY-03 partenaire maître à l'atout, montée impossible : atout inférieur permis",
            trick: &[8, 3, 9], // Nord coupe du V♠
            hand: &[0, 5, 20],
            legacy: &[0, 5, 20],
            house: &[0, 5, 20],
        },
        PlayCase {
            name: "PLAY-03 partenaire maître à l'atout, que des atouts : monter si possible",
            trick: &[8, 4, 9],
            hand: &[0, 5, 6],
            legacy: &[0, 5, 6],
            house: &[5, 6],
        },
        PlayCase {
            name: "PLAY-03 partenaire maître, pas d'atout : défausse libre",
            trick: &[8, 4, 9],
            hand: &[16, 20, 28],
            legacy: &[16, 20, 28],
            house: &[16, 20, 28],
        },
    ];

    /// T03 : un cas par branche de l'arbre PLAY, masque exact, dans les deux profils.
    #[test]
    fn play_decision_tree_gives_exact_masks_in_both_profiles() {
        let house = house_coinche();
        for case in PLAY_CASES {
            let legacy_state = south_to_play(case.trick, case.hand);
            assert_eq!(legal_plays(&legacy_state), cards(case.legacy), "upstream_legacy : {}", case.name);
            let mut house_state = legacy_state;
            house_state.ruleset = house;
            assert_eq!(legal_plays(&house_state), cards(case.house), "house_coinche : {}", case.name);
        }
        // PLAY-04 : l'entame est libre.
        let mut lead = make_playing_state(0, [0, cards(&[0, 5, 12, 20]), 0, 0]);
        assert_eq!(legal_plays(&lead), cards(&[0, 5, 12, 20]));
        lead.ruleset = house;
        assert_eq!(legal_plays(&lead), cards(&[0, 5, 12, 20]));
    }

    /// 10 000 donnes aléatoires sous tes règles : jamais de masque vide, toujours dans
    /// la main, et toujours inclus dans le masque `upstream_legacy` (tes règles ne font
    /// que retirer des coups). Conservation des 32 cartes et des 162 points.
    #[test]
    fn house_legality_holds_on_random_deals() {
        let house = house_coinche();
        let mut seed = 0x9_1A7_0001u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let mut narrower = 0;
        for _ in 0..10_000 {
            let mut deck: Vec<Card> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| cards(&deck[p * 8..p * 8 + 8]));
            let mut state = make_playing_state((next() % 4) as u8, hands);
            state.ruleset = house;
            let mut played = 0;
            while state.phase == Phase::Playing {
                let hand = state.hands[state.current_player as usize];
                let legal = legal_plays(&state);
                let legacy = legal_plays(&GameState { ruleset: Default::default(), ..state });
                assert_ne!(legal, 0, "masque vide");
                assert_eq!(legal & !hand, 0, "carte hors de la main");
                assert_eq!(legal & !legacy, 0, "coup légal chez toi mais pas sous upstream_legacy");
                narrower += usize::from(legal != legacy);
                let k = next() % legal.count_ones() as usize;
                let mut m = legal;
                for _ in 0..k {
                    m &= m - 1;
                }
                apply_play(&mut state, m.trailing_zeros() as Card);
                played += 1;
            }
            assert_eq!(played, 32);
            assert_eq!(state.played_cards, u32::MAX);
            assert_eq!(state.tricks_won[0] + state.tricks_won[1], 8);
            assert_eq!(state.points[0] as u16 + state.points[1] as u16, if state.tricks_won.contains(&8) { 252 } else { 162 });
        }
        assert!(narrower > 1000, "tes règles devraient restreindre souvent : {narrower}");
    }

    /// Joue la donne jusqu'au bout, chaque joueur posant sa plus petite carte légale.
    fn play_out(mut state: GameState) -> GameState {
        while state.phase == Phase::Playing {
            let card = legal_plays(&state).trailing_zeros() as Card;
            apply_play(&mut state, card);
        }
        state
    }

    /// Nord entame, atout pique.
    fn north_leads(hands: [CardSet; 4]) -> GameState {
        let mut state = make_playing_state(0, hands);
        state.trick_lead = 0;
        state.current_player = 0;
        state
    }

    /// T06 (RUL-04) : huit plis répartis dans un camp, c'est un capot d'équipe et pas
    /// une générale ; huit plis d'un seul joueur, c'est une générale.
    #[test]
    fn trick_winners_tell_a_team_capot_from_a_generale() {
        use crate::scoring::{DealOutcome, Sweep};
        // Cartes : couleur × 8 + rang (7, 8, 9, V, D, R, 10, A).
        let (spades, hearts, diamonds, clubs) = (0u8, 8u8, 16u8, 24u8);
        let suit = |s: u8| cards(&(s..s + 8).collect::<Vec<_>>());

        // Nord : V 9 10 A d'atout et les petits cœurs ; Sud : les petits atouts et les
        // gros cœurs. Nord gagne les quatre plis d'atout, puis Sud les quatre cœurs.
        let north = cards(&[spades + 2, spades + 3, spades + 6, spades + 7, hearts, hearts + 1, hearts + 2, hearts + 3]);
        let south = cards(&[spades, spades + 1, spades + 4, spades + 5, hearts + 4, hearts + 5, hearts + 6, hearts + 7]);
        let state = play_out(north_leads([north, suit(diamonds), south, suit(clubs)]));
        assert_eq!(state.tricks_won, [8, 0]);
        let winners: Vec<_> = (0..8).map(|i| state.trick_winner_at(i)).collect();
        assert_eq!(winners, [0, 0, 0, 0, 2, 2, 2, 2].map(Some));
        assert_eq!(state.tricks_by_player(), [4, 0, 4, 0]);
        assert_eq!(DealOutcome::from_state(&state).sweep, Sweep::Team(0), "capot sans générale");

        // Nord a tous les atouts : il fait les huit plis seul.
        let state = play_out(north_leads([suit(spades), suit(hearts), suit(diamonds), suit(clubs)]));
        assert_eq!(state.tricks_by_player(), [8, 0, 0, 0]);
        assert_eq!(DealOutcome::from_state(&state).sweep, Sweep::Player(0), "générale détectée");
    }

    /// Les gagnants mémorisés sont ceux que l'on retrouve en rejouant l'historique
    /// des plis, à chaque pli de donnes aléatoires ; un pli pas encore joué n'en a pas.
    #[test]
    fn trick_winners_match_the_trick_history() {
        let mut seed = 0x7121_C4E5u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        for _ in 0..500 {
            let mut deck: Vec<Card> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| cards(&deck[p * 8..p * 8 + 8]));
            let mut state = make_playing_state((next() % 4) as u8, hands);
            while state.phase == Phase::Playing {
                let legal = legal_plays(&state);
                let k = next() % legal.count_ones() as usize;
                let mut m = legal;
                for _ in 0..k {
                    m &= m - 1;
                }
                apply_play(&mut state, m.trailing_zeros() as Card);

                let played = (state.tricks_won[0] + state.tricks_won[1]) as usize;
                let mut leader = 1u8; // `make_playing_state` fait entamer Est
                let mut counts = [0u8; 4];
                for i in 0..8 {
                    if i < played {
                        let w = trick_winner(&state.trick_history[i], leader, &state.contract);
                        assert_eq!(state.trick_winner_at(i), Some(w), "pli {i}");
                        counts[w as usize] += 1;
                        leader = w;
                    } else {
                        assert_eq!(state.trick_winner_at(i), None, "pli {i} pas encore joué");
                    }
                }
                assert_eq!(state.tricks_by_player(), counts);
                assert_eq!([counts[0] + counts[2], counts[1] + counts[3]], state.tricks_won);
                // La CFN rejoue les plis : elle retrouve les mêmes gagnants.
                if state.phase == Phase::Playing {
                    let parsed = GameState::from_cfn(&state.to_cfn()).expect("CFN relue");
                    assert_eq!(parsed.trick_winners, state.trick_winners, "{}", state.to_cfn());
                }
            }
        }
    }

    #[test]
    fn belote_facts_empty_before_either_trump_honour_falls() {
        let state = make_playing_state(
            0,
            [
                cards(&[0, 1, 2, 3, 6, 7, 14, 15]),
                cards(&[QS, KS, 8, 9, 10, 11, 12, 13]),
                cards(&[16, 17, 18, 19, 20, 21, 22, 23]),
                cards(&[24, 25, 26, 27, 28, 29, 30, 31]),
            ],
        );
        assert!(belote_facts(&state).is_empty());
    }

    #[test]
    fn belote_facts_forces_the_second_card_of_an_announced_belote() {
        let mut state = make_playing_state(
            0,
            [
                cards(&[0, 1, 2, 3, 6, 7, 14, 15]),
                cards(&[QS, KS, 8, 9, 10, 11, 12, 13]),
                cards(&[16, 17, 18, 19, 20, 21, 22, 23]),
                cards(&[24, 25, 26, 27, 28, 29, 30, 31]),
            ],
        );
        apply_play(&mut state, KS); // siège 1 annonce « belote »
        assert_eq!(state.belote[1], 1);

        let facts = belote_facts(&state);
        assert_eq!(facts.held[1], card_to_bit(QS), "la Dame est chez l'annonceur");
        for p in [0usize, 2, 3] {
            assert_eq!(facts.banned[p], card_to_bit(QS), "et nulle part ailleurs");
        }
        // Le piège : l'annonceur voit `belote == 0` du côté du camp adverse, et
        // une lecture par camp au lieu de par siège lui interdirait sa propre Dame.
        assert_eq!(facts.banned[1], 0);

        let mut world = state.hands;
        assert!(facts.allows(&world));
        world[1] &= !card_to_bit(QS);
        world[0] |= card_to_bit(QS);
        assert!(!facts.allows(&world), "monde impossible : Dame déplacée");
    }

    #[test]
    fn belote_facts_bans_the_other_honour_when_nobody_announced() {
        let mut state = make_playing_state(
            0,
            [
                cards(&[0, 1, 2, 3, 6, 7, 15, 23]),
                cards(&[KS, 8, 9, 10, 11, 12, 13, 14]),
                cards(&[QS, 16, 17, 18, 19, 20, 21, 22]),
                cards(&[24, 25, 26, 27, 28, 29, 30, 31]),
            ],
        );
        apply_play(&mut state, KS); // Roi d'atout, sans annonce
        assert_eq!(state.belote, [0, 0]);

        let facts = belote_facts(&state);
        assert_eq!(facts.held, [0; 4], "rien n'est placé, seulement exclu");
        assert_eq!(facts.banned[1], card_to_bit(QS));
        for p in [0usize, 2, 3] {
            assert_eq!(facts.banned[p], 0, "on n'apprend rien sur les autres");
        }
    }

    #[test]
    fn belote_facts_empty_after_rebelote() {
        let mut state = make_playing_state(
            0,
            [
                cards(&[0, 1, 2, 3, 6, 7, 14, 15]),
                cards(&[QS, KS, 8, 9, 10, 11, 12, 13]),
                cards(&[16, 17, 18, 19, 20, 21, 22, 23]),
                cards(&[24, 25, 26, 27, 28, 29, 30, 31]),
            ],
        );
        apply_play(&mut state, KS); // belote
        apply_play(&mut state, 16); // siège 2, carreau
        apply_play(&mut state, 24); // siège 3, trèfle
        apply_play(&mut state, 0); // siège 0, 7 d'atout — le siège 1 remporte le pli
        assert_eq!(state.current_player, 1);
        assert!(!belote_facts(&state).is_empty(), "la Dame est encore en main");

        apply_play(&mut state, QS); // rebelote
        assert_eq!(state.belote[1], 2);
        assert!(
            belote_facts(&state).is_empty(),
            "les deux cartes sont tombées : plus rien à déduire"
        );
    }

    #[test]
    fn test_leader_plays_anything() {
        let hands = [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000];
        let state = make_playing_state(0, hands); // Spades trump
        let legal = legal_plays(&state);
        assert_eq!(legal, 0xFF00); // P1 can play any of their 8 cards
    }

    #[test]
    fn test_must_follow_suit() {
        let mut state = make_playing_state(1, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
        // P1 leads 7H (card 8)
        state.current_trick[1] = make_card(Suit::Hearts, 0); // 7H
        state.trick_count = 1;
        state.current_player = 2;

        // P2 has all diamonds - can they follow hearts? No → play anything
        let legal = legal_plays(&state);
        assert_eq!(legal, 0xFF_0000); // all diamonds (can't follow, partner hasn't played, must trump... but no trump)

        // Actually P2 has diamonds, trump is hearts.
        // P2 can't follow hearts AND has no trump (hearts) → discard anything
        assert_eq!(legal, 0xFF_0000);
    }

    #[test]
    fn test_must_follow_lead_suit() {
        // P1 leads Spade, P2 has some spades → must play a spade
        let mut state = make_playing_state(1, [
            0xFF,           // P0: all spades
            0xFF00,         // P1: all hearts
            0x0F | 0xF0_0000, // P2: 7S,8S,9S,JS + some diamonds
            0xFF00_0000,    // P3: all clubs
        ]);
        // P1 leads 7H
        state.current_trick[1] = make_card(Suit::Hearts, 0);
        state.trick_count = 1;
        state.current_player = 2;

        // P2 has no hearts. Trump is hearts. P2 has no trump either.
        // Spades in P2's hand: 0x0F. No hearts (trump).
        // Partner (P0) hasn't played yet. No trump → discard anything.
        let legal = legal_plays(&state);
        assert_eq!(legal, state.hands[2]); // can play anything
    }

    #[test]
    fn test_must_cut_with_trump() {
        // Trump: Spades (0). Lead: Hearts.
        // P2 has no hearts but has spades (trump) → must cut
        let mut state = make_playing_state(0, [
            0xFF,                       // P0: all spades
            0xFF00,                     // P1: all hearts
            0x0300_0000 | 0x03_0000,    // P2: 7C,8C,7D,8D
            0xFC00_0000,                // P3: rest of clubs
        ]);

        // Wait, P2 has no trump (spades) in this setup. Let me fix.
        // Trump = Spades (0). P2 needs some spades.
        state.hands[0] = 0xF0;           // P0: Q,K,10,A of spades
        state.hands[2] = 0x0F | 0x0F_0000; // P2: 7,8,9,J of spades + 7,8,9,J of diamonds

        state.current_trick[1] = make_card(Suit::Hearts, 0); // P1 leads 7H
        state.trick_count = 1;
        state.current_player = 2;

        // P2 can't follow hearts. Has trump (spades: 0x0F). Partner (P0) hasn't played.
        // Must cut with trump. No trump on table yet → any trump.
        let legal = legal_plays(&state);
        assert_eq!(legal, 0x0F); // only spades (trump)
    }

    #[test]
    fn test_partner_master_can_discard() {
        // Trump: Spades (0). Lead: Hearts by P1. P2 plays AH (wins). P3 must play.
        // P3 has no hearts but has trump. Partner (P1) is NOT master (P2 is master).
        // So P3 must cut.

        // Now test when partner IS master:
        // P1 leads AH. P2 plays 7D (discard). P3: partner is P1, P1 has AH (winning).
        let mut state = make_playing_state(0, [
            0xF0,           // P0
            0xFF00,         // P1: all hearts
            0xFF_0000,      // P2: all diamonds
            0x0F | 0xF000_0000, // P3: 7,8,9,J spades + some clubs
        ]);

        state.trick_lead = 1;
        state.current_trick[1] = make_card(Suit::Hearts, 7); // P1 leads AH
        state.current_trick[2] = make_card(Suit::Diamonds, 0); // P2 plays 7D (discard)
        state.trick_count = 2;
        state.current_player = 3;

        // P3's partner is P1. P1 played AH which is currently winning. Partner IS master.
        // P3 can play anything.
        let legal = legal_plays(&state);
        assert_eq!(legal, state.hands[3]);
    }

    #[test]
    fn test_ne_pisse_pas() {
        // Trump: Spades (0). Lead: Hearts. Opponent plays trump (overcut).
        // Player has only lower trumps → "ne pisse pas" → can discard.
        let _state = make_playing_state(0, [
            0xFF_0000,      // P0: all diamonds
            0xFF00,         // P1: all hearts
            0x01 | 0xFF00_0000, // P2: 7S (weakest trump) + all clubs
            0xFE,           // P3: 8S-AS (all other spades)
        ]);

        // Trump: Clubs (3). Lead: Hearts.
        let mut state = make_playing_state(3, [
            0xFF_0000,      // P0: all diamonds
            0xFF00,         // P1: all hearts
            0x03 | 0x0300_0000, // P2: 7S,8S + 7C,8C
            0xFC00_0000,    // P3: 9C-AC (strong clubs)
        ]);

        // P1 leads AH. P3 (opponent of P2) cuts with JC (strong trump).
        // But trick order: P1 leads, P2 next, P3 next, P0 next.
        state.trick_lead = 1;
        state.current_trick[1] = make_card(Suit::Hearts, 7); // P1: AH
        // Actually I need P3 to have played before P2. Let me use a different lead.
        // Lead = P3, so: P3 leads, P0, P1, P2.
        state.trick_lead = 3;
        state.current_trick[3] = make_card(Suit::Hearts, 7); // P3: AH (lead)
        state.current_trick[0] = make_card(Suit::Diamonds, 0); // P0: 7D (discard)
        state.current_trick[1] = make_card(Suit::Hearts, 6); // P1: 10H (follows suit but lower)
        // Hmm, P3 leads AH. Trump is clubs. AH is winning (no trump played).
        // P2 is next. P2 can't follow hearts. P2's partner is P0 (who discarded, not winning).
        // Opponent P3 is winning with AH. P2 must cut.
        // P2 has 7C, 8C (trump). No opponent trump on table → must cut with any trump.
        state.trick_count = 3;
        state.current_player = 2;
        let legal = legal_plays(&state);
        // Should be just the two club trumps (7C and 8C)
        assert_eq!(legal, 0x0300_0000);

        // Now test "ne pisse pas": opponent already trumped with a strong trump
        // P3 leads 7D. P0 plays AD (follows). P1 cuts with JC (trump). P2 next.
        let mut state2 = make_playing_state(3, [
            0xFF_0000,       // P0: all diamonds
            0x08_0000 | 0x0800_0000, // P1: JD + JC (trump Jack)
            0x03 | 0x0300_0000, // P2: 7S,8S + 7C,8C (weak trump)
            0xFF00,          // P3: all hearts -- wait needs diamonds to lead
        ]);
        // Fix: give P3 some diamonds
        state2.hands[3] = 0xF0_0000 | 0xF000; // P3: Q,K,10,A diamonds + some hearts
        state2.hands[0] = 0x0F_0000; // P0: 7,8,9,J diamonds
        state2.hands[1] = 0xF000 | 0x0800_0000; // P1: Q,K,10,A hearts + JC (trump)

        state2.trick_lead = 3;
        state2.current_trick[3] = make_card(Suit::Diamonds, 4); // P3: QD
        state2.current_trick[0] = make_card(Suit::Diamonds, 0); // P0: 7D
        state2.current_trick[1] = make_card(Suit::Clubs, 3); // P1: JC (trump - strongest!)
        state2.trick_count = 3;
        state2.current_player = 2;

        // P2 can't follow diamonds, has trump (7C, 8C) but both are weaker than JC.
        // "Ne pisse pas": can't overtrump → can discard non-trump OR undertrump.
        let legal2 = legal_plays(&state2);
        // Should include all P2's cards: 7S, 8S (non-trump discard) + 7C, 8C (undertrump)
        assert_eq!(legal2, state2.hands[2]);
    }

    #[test]
    fn test_partner_cut_only_trump_is_free_choice() {
        // Partner cut a non-trump lead and holds the trick, and trump is all we have left.
        // FFB contrée §2.3: no obligation whatsoever — an *undertrump* is explicitly allowed,
        // and 2015 §4 calls it "le seul cas de figure où il est permis de jouer un atout
        // inférieur". Before 2026-08-01 this engine forced an overtrump here, following the
        // single FFB edition that drops the negation from that sentence.
        //
        // Trump: Clubs (bits 24..31, trump strength 7<8<Q<K<10<A<9<J).
        // P1 leads 7D. P2 (P0's partner) cuts with 8C. P3 discards 7H. P0 to play.
        let mut state = make_playing_state(3, [
            0,                  // P0: set per case below
            0x0F_0000,          // P1: 7,8,9,J diamonds
            0x0200_0000,        // P2: 8C only (cuts)
            0xF0_0000 | 0xFF00, // P3: Q,K,10,A diamonds + all hearts
        ]);
        state.trick_lead = 1;
        state.current_trick[1] = make_card(Suit::Diamonds, 0); // lead 7D
        state.current_trick[2] = make_card(Suit::Clubs, 1); // partner cuts with 8C
        state.current_trick[3] = make_card(Suit::Hearts, 0); // opponent discards
        state.trick_count = 3;
        state.current_player = 0;

        // Only trumps stronger than partner's → all legal (nothing to arbitrate).
        state.hands[0] = 0x8400_0000; // 9C + AC
        assert_eq!(legal_plays(&state), state.hands[0]);

        // Only a *weaker* trump → legal, and it is the whole point of the rule.
        state.hands[0] = 0x0100_0000; // 7C
        assert_eq!(legal_plays(&state), 0x0100_0000);

        // Mixed weak + strong → BOTH legal. This is the assertion that flipped:
        // the engine used to return AC alone, forcing the overtrump.
        state.hands[0] = 0x8100_0000; // 7C + AC
        assert_eq!(legal_plays(&state), 0x8100_0000);
    }

    #[test]
    fn test_rule4_partner_cut_with_non_trump_cards_can_discard() {
        // When partner has cut and is master, but we have non-trump cards too,
        // Rule 2.1 applies: can play anything (discard).
        // Trump: Clubs (3).
        let mut state = make_playing_state(3, [
            0x0300_0000 | 0x03, // P0: 7C,8C (trump) + 7S,8S (non-trump)
            0x0F_0000,          // P1: 7,8,9,J diamonds
            0x0400_0000,        // P2: 9C (partner of P0, cuts)
            0xF0_0000 | 0xFF00, // P3: diamonds + hearts
        ]);

        state.trick_lead = 1;
        state.current_trick[1] = make_card(Suit::Diamonds, 0); // P1: 7D (lead)
        state.current_trick[2] = make_card(Suit::Clubs, 2);    // P2: 9C (partner cuts)
        state.current_trick[3] = make_card(Suit::Hearts, 0);   // P3: 7H (discard)
        state.trick_count = 3;
        state.current_player = 0;

        // P0 has both trump and non-trump → can play anything
        let legal = legal_plays(&state);
        assert_eq!(legal, state.hands[0]);
    }

    #[test]
    fn test_partner_master_no_cut_only_trump() {
        // Partner is master with non-trump (led the suit and winning), we only have trump.
        // Rule 2.1: can play anything (= any trump since that's all we have).
        // Trump: Clubs (3). Lead suit: Diamonds.
        let mut state = make_playing_state(3, [
            0x0300_0000,        // P0: 7C,8C (only trump)
            0xF0_0000,          // P1: Q,K,10,A diamonds
            0x0F_0000,          // P2: 7,8,9,J diamonds (partner of P0)
            0xFF00,             // P3: all hearts
        ]);

        // P2 leads AD (strongest diamond, non-trump). P3 plays 7H (discard). P0 to play.
        // Wait, P2 leads so order is P2, P3, P0, P1.
        state.trick_lead = 2;
        state.current_trick[2] = make_card(Suit::Diamonds, 7); // P2: AD (lead, winning)
        state.current_trick[3] = make_card(Suit::Hearts, 0);   // P3: 7H (discard)
        state.trick_count = 2;
        state.current_player = 0;

        // Partner P2 is winning with AD (non-trump, no cut). P0 only has trump.
        // No cut involved → Rule 2.1: play anything = both trumps.
        let legal = legal_plays(&state);
        assert_eq!(legal, state.hands[0]); // 7C + 8C, no overtrump required
    }

    #[test]
    fn test_apply_play_basic() {
        let mut state = make_playing_state(2, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
        // Diamonds trump. P1 leads.
        state.current_player = 1;
        state.trick_lead = 1;

        apply_play(&mut state, make_card(Suit::Hearts, 7)); // P1: AH
        assert_eq!(state.trick_count, 1);
        assert_eq!(state.current_player, 2);
        assert!(state.hands[1] & card_to_bit(make_card(Suit::Hearts, 7)) == 0);

        apply_play(&mut state, make_card(Suit::Diamonds, 0)); // P2: 7D (can't follow hearts)
        assert_eq!(state.trick_count, 2);
        assert_eq!(state.current_player, 3);
        // P2 should be marked void in hearts
        assert!(state.voids[2] & (1 << Suit::Hearts as u8) != 0);
    }

    #[test]
    fn test_full_trick_resolution() {
        let mut state = make_playing_state(2, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]);
        // Diamonds trump. P1 leads AH.
        state.current_player = 1;
        state.trick_lead = 1;

        apply_play(&mut state, make_card(Suit::Hearts, 7)); // P1: AH (11 pts plain)
        apply_play(&mut state, make_card(Suit::Diamonds, 0)); // P2: 7D (trump, 0 pts)
        apply_play(&mut state, make_card(Suit::Clubs, 0)); // P3: 7C (0 pts)
        apply_play(&mut state, make_card(Suit::Spades, 0)); // P0: 7S (0 pts)

        // 7D (trump) beats AH, P2 (team NS=0) wins
        assert_eq!(state.tricks_won[0], 1);
        assert_eq!(state.points[0], 11); // AH(11) + 7D(0) + 7C(0) + 7S(0) = 11
        assert_eq!(state.trick_lead, 2); // P2 leads next
        assert_eq!(state.trick_count, 0);
    }

    // ── SRCH-01 : ce qu'un coup apprend aux autres joueurs ──

    /// Cas nommés, atout pique, Sud joue `card` : déduction exacte dans les deux profils.
    #[test]
    fn play_deduction_names_what_each_profile_reveals() {
        let house = house_coinche();
        let none = PlayDeduction::default();
        // (nom, pli, main de Sud, carte jouée, legacy, tes règles)
        let cases: &[(&str, &[Card], &[Card], Card, PlayDeduction, PlayDeduction)] = &[
            (
                "adversaire coupe, Sud défausse : plafond legacy, plus d'atout chez toi",
                &[15, 8, 0], // Ouest A♥, Nord 7♥, Est 7♠ (coupe, maître)
                &[20, 28],
                20,
                PlayDeduction { voids: 0b0010, trump_ceiling: Some(0), lead_ceiling: None },
                PlayDeduction { voids: 0b0011, trump_ceiling: None, lead_ceiling: None },
            ),
            (
                "personne n'a coupé, Sud défausse : plus d'atout dans les deux",
                &[15, 9, 10], // Ouest A♥ maître, Nord 8♥, Est 9♥
                &[20, 28],
                20,
                PlayDeduction { voids: 0b0011, trump_ceiling: None, lead_ceiling: None },
                PlayDeduction { voids: 0b0011, trump_ceiling: None, lead_ceiling: None },
            ),
            (
                "partenaire maître par la coupe, Sud coupe sous lui : plafond chez toi seulement",
                &[15, 6, 9], // Ouest A♥, Nord 10♠ (maître), Est 8♥
                &[0, 20],
                0,
                PlayDeduction { voids: 0b0010, trump_ceiling: None, lead_ceiling: None },
                PlayDeduction { voids: 0b0010, trump_ceiling: Some(6), lead_ceiling: None },
            ),
            (
                "partenaire maître, Sud défausse : seulement la couleur demandée",
                &[9, 15, 10], // Ouest 8♥, Nord A♥ (maître), Est 9♥
                &[0, 20],
                20,
                PlayDeduction { voids: 0b0010, trump_ceiling: None, lead_ceiling: None },
                PlayDeduction { voids: 0b0010, trump_ceiling: None, lead_ceiling: None },
            ),
            (
                "atout demandé, Sud ne monte pas : plafond dans les deux",
                &[2, 0, 1], // Ouest 9♠, Nord 7♠, Est 8♠
                &[4, 20],
                4,
                PlayDeduction { voids: 0, trump_ceiling: Some(2), lead_ceiling: None },
                PlayDeduction { voids: 0, trump_ceiling: Some(2), lead_ceiling: None },
            ),
            ("Sud fournit à la couleur : rien", &[9], &[15, 0], 15, none, none),
        ];
        for &(name, trick, hand, card, legacy, mine) in cases {
            let legacy_state = south_to_play(trick, hand);
            assert_ne!(legal_plays(&legacy_state) & card_to_bit(card), 0, "coup illégal : {name}");
            assert_eq!(play_deduction(&legacy_state, card), legacy, "upstream_legacy : {name}");
            let mut house_state = legacy_state;
            house_state.ruleset = house;
            assert_ne!(legal_plays(&house_state) & card_to_bit(card), 0, "coup illégal chez toi : {name}");
            assert_eq!(play_deduction(&house_state, card), mine, "house_coinche : {name}");

            // Les vides tenus par le moteur suivent la même déduction sous tes règles, et la
            // seule couleur demandée sous upstream_legacy.
            let (mut a, mut b) = (legacy_state, house_state);
            apply_play(&mut a, card);
            apply_play(&mut b, card);
            let lead_suit = card_suit(trick[0]) as u8;
            let followed = card_suit(card) as u8 == lead_suit;
            assert_eq!(a.voids[2], if followed { 0 } else { 1 << lead_suit }, "{name}");
            assert_eq!(b.voids[2], mine.voids, "{name}");
        }
    }

    /// La déduction est **exacte** : sur des donnes aléatoires, une carte `x` est exclue
    /// de la main du joueur si et seulement si la main `{carte jouée, x}` aurait rendu le
    /// coup illégal (la main la moins contrainte qui contient les deux). Elle est vraie de
    /// la main réelle, et sous tes règles les vides du moteur en sont l'union exacte.
    #[test]
    fn play_deduction_is_exactly_what_legality_reveals() {
        let house = house_coinche();
        let mut seed = 0x5_EA4C_0001u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let mut seen = [[0usize; 2]; 2]; // [profil][vide d'atout, plafond]
        for deal in 0..4_000 {
            let mine = deal % 2 == 1;
            let mut deck: Vec<Card> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| cards(&deck[p * 8..p * 8 + 8]));
            let mut state = make_playing_state((next() % 4) as u8, hands);
            if mine {
                state.ruleset = house;
            }
            let trump = state.contract.trump_suit();
            let mut expected_voids = [0u8; 4];
            while state.phase == Phase::Playing {
                let legal = legal_plays(&state);
                let mut m = legal;
                for _ in 0..next() % legal.count_ones() as usize {
                    m &= m - 1;
                }
                let card = m.trailing_zeros() as Card;
                let player = state.current_player as usize;
                let d = play_deduction(&state, card);
                let excluded = |x: Card| {
                    d.voids & (1 << card_suit(x) as u8) != 0
                        || (card_suit(x) == trump && d.absent_trump_ranks() & (1 << card_rank(x)) != 0)
                };
                let on_trick = state.current_trick.iter().filter(|&&c| c != EMPTY).fold(0, |a, &c| a | card_to_bit(c));
                for x in CardIter(ALL_CARDS & !state.played_cards & !on_trick & !card_to_bit(card)) {
                    let mut probe = state;
                    probe.hands[player] = card_to_bit(card) | card_to_bit(x);
                    let possible = legal_plays(&probe) & card_to_bit(card) != 0;
                    assert_eq!(excluded(x), !possible, "carte {x}, coup {card}, tes règles : {mine}");
                }
                for x in CardIter(state.hands[player]) {
                    assert!(!excluded(x), "déduction fausse sur la main réelle : {x}");
                }
                seen[mine as usize][0] += usize::from(d.voids & (1 << trump as u8) != 0);
                seen[mine as usize][1] += usize::from(d.trump_ceiling.is_some());
                expected_voids[player] |= if mine || state.trick_count == 0 {
                    d.voids
                } else {
                    d.voids & (1 << card_suit(state.current_trick[state.trick_lead as usize]) as u8)
                };
                apply_play(&mut state, card);
                assert_eq!(state.voids, expected_voids);
            }
        }
        assert!(seen.iter().flatten().all(|&n| n > 100), "cas trop rares : {seen:?}");
    }

    // ── TRU-02 : légalité en tout-atout et sans-atout ──

    /// Un cas TA/SA : Sud joue après les cartes `trick` (comme pour PLY-01), sous
    /// `house_coinche`, et le masque exact attendu.
    struct ModeCase {
        name: &'static str,
        trump: u8,
        trick: &'static [Card],
        hand: &'static [Card],
        legal: &'static [Card],
    }

    // Pique 0–7, cœur 8–15, carreau 16–23, trèfle 24–31 (7, 8, 9, V, D, R, 10, A).
    const MODE_CASES: &[ModeCase] = &[
        ModeCase {
            name: "TA : monter dans la couleur demandée, partenaire compris",
            trump: TRUMP_ALL,
            trick: &[1, 6, 0],     // Ouest 8♠, Nord 10♠ (partenaire maître), Est 7♠
            hand: &[3, 4, 12, 20], // V♠ D♠ D♥ D♦
            legal: &[3],
        },
        ModeCase {
            name: "TA : fournir sans pouvoir monter",
            trump: TRUMP_ALL,
            trick: &[2, 0, 1],     // Ouest 9♠, Nord 7♠, Est 8♠
            hand: &[4, 5, 15],     // D♠ R♠ A♥
            legal: &[4, 5],
        },
        ModeCase {
            name: "TA : monter sur un adversaire, plusieurs cartes plus fortes",
            trump: TRUMP_ALL,
            trick: &[22],          // Est 10♦
            hand: &[16, 18, 19, 23, 12], // 7♦ 9♦ V♦ A♦ D♥
            legal: &[18, 19, 23],
        },
        ModeCase {
            name: "TA : sans la couleur demandée, défausse libre (pas de coupe)",
            trump: TRUMP_ALL,
            trick: &[15, 8, 9],    // Ouest A♥, Nord 7♥, Est 8♥
            hand: &[3, 18, 29],    // V♠ 9♦ R♣
            legal: &[3, 18, 29],
        },
        ModeCase {
            name: "SA : fournir, sans obligation de monter",
            trump: TRUMP_NONE,
            trick: &[13, 8, 9],    // Ouest R♥, Nord 7♥, Est 8♥
            hand: &[15, 12, 5],    // A♥ D♥ R♠
            legal: &[15, 12],
        },
        ModeCase {
            name: "SA : sans la couleur demandée, défausse libre",
            trump: TRUMP_NONE,
            trick: &[12, 8, 9],
            hand: &[3, 18, 29],
            legal: &[3, 18, 29],
        },
    ];

    /// T03 pour TA et SA : masques exacts, et l'entame reste libre.
    #[test]
    fn all_trump_and_no_trump_legality_gives_exact_masks() {
        let house = house_coinche();
        for case in MODE_CASES {
            let mut state = south_to_play(case.trick, case.hand);
            state.ruleset = house;
            state.contract.trump = case.trump;
            assert_eq!(legal_plays(&state), cards(case.legal), "{}", case.name);
        }
        for trump in [TRUMP_ALL, TRUMP_NONE] {
            let mut lead = make_playing_state(trump, [0, cards(&[0, 5, 12, 20]), 0, 0]);
            lead.ruleset = house;
            assert_eq!(legal_plays(&lead), cards(&[0, 5, 12, 20]));
        }
    }

    /// Donnes aléatoires en TA et en SA sous `house_coinche` : le masque suit la règle
    /// du §4 (fournir, monter en TA, défausse libre sinon), n'est jamais vide, et la
    /// donne garde ses 32 cartes et ses 162 points (252 au capot). Une défausse marque
    /// le vide dans la couleur demandée.
    #[test]
    fn all_trump_and_no_trump_deals_follow_the_rules() {
        let house = house_coinche();
        let mut seed = 0x7A02u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let mut overtakes = 0;
        for n in 0..6_000usize {
            let trump = if n % 2 == 0 { TRUMP_ALL } else { TRUMP_NONE };
            let mut deck: Vec<u8> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| deck[p * 8..p * 8 + 8].iter().fold(0u32, |a, &c| a | 1 << c));
            let mut state = make_playing_state(trump, hands);
            state.ruleset = house;
            state.trick_lead = (n % 4) as u8;
            state.current_player = state.trick_lead;
            while state.phase == Phase::Playing {
                let seat = state.current_player as usize;
                let hand = state.hands[seat];
                let mask = legal_plays(&state);
                assert!(mask != 0 && mask & !hand == 0);
                if state.trick_count == 0 {
                    assert_eq!(mask, hand);
                } else {
                    let lead_suit = card_suit(state.current_trick[state.trick_lead as usize]);
                    let follow = cards_in_suit(hand, lead_suit);
                    let expected = if follow == 0 {
                        hand
                    } else if trump == TRUMP_ALL {
                        // Plus forte carte de la couleur demandée déjà posée, ordre de l'atout.
                        let best = (0..4)
                            .map(|s| state.current_trick[s])
                            .filter(|&c| c != EMPTY && card_suit(c) == lead_suit)
                            .map(|c| TRUMP_STRENGTH[card_rank(c) as usize])
                            .max()
                            .unwrap();
                        let higher = (0..32u8)
                            .filter(|&c| follow >> c & 1 == 1 && TRUMP_STRENGTH[card_rank(c) as usize] > best)
                            .fold(0, |a, c| a | 1 << c);
                        overtakes += usize::from(higher != 0 && higher != follow);
                        if higher != 0 { higher } else { follow }
                    } else {
                        follow
                    };
                    assert_eq!(mask, expected, "donne {n}");
                }
                let card = (0..32u8).filter(|&c| mask >> c & 1 == 1).nth(next() % mask.count_ones() as usize).unwrap();
                let lead_suit = (state.trick_count > 0).then(|| card_suit_u8(state.current_trick[state.trick_lead as usize]));
                apply_play(&mut state, card);
                if let Some(suit) = lead_suit.filter(|&s| s != card_suit_u8(card)) {
                    assert!(state.voids[seat] >> suit & 1 == 1, "vide non noté");
                }
            }
            assert_eq!(state.hands, [0; 4]);
            assert_eq!(state.played_cards, u32::MAX);
            let total = state.points[0] + state.points[1];
            assert!(total == 162 || total == 252, "donne {n} : {total}");
            // TRU-03 : la belote d'atout couleur ne sert pas ; en TA, une par couleur chez
            // qui tenait Dame et Roi, en SA aucune. L'annonce suit les mains initiales.
            assert_eq!(state.belote, [0, 0]);
            for suit in 0..4u8 {
                let pair = cards(&[suit * 8 + 4, suit * 8 + 5]);
                let holder = (0..4u8).find(|&p| hands[p as usize] & pair == pair);
                let expected = match holder {
                    Some(p) if trump == TRUMP_ALL => (2, p),
                    _ => (0, 0),
                };
                assert_eq!(state.belote_in_suit(suit), expected, "donne {n}, couleur {suit}");
            }
            let belote = crate::scoring::DealOutcome::from_state(&state).belote;
            assert_eq!(belote, crate::scoring::final_belote(&hands, &[0; 4], trump), "donne {n}");
        }
        assert!(overtakes > 1000, "{overtakes}");
    }

    // ── TRU-03 : belotes en tout-atout et sans-atout ──

    /// Est (1) entame et tient les quatre paires Dame-Roi ; Nord a 7♠ 8♠ 9♠ V♠ 10♠ A♠
    /// 7♥ 8♥, Sud le reste des cœurs et des carreaux, Ouest le reste.
    fn four_pairs_hands() -> [CardSet; 4] {
        let north = cards(&[0, 1, 2, 3, 6, 7, 8, 9]);
        let east = cards(&[4, 5, 12, 13, 20, 21, 28, 29]);
        let south = cards(&[10, 11, 14, 15, 16, 17, 18, 19]);
        let west = !(north | east | south);
        [north, east, south, west]
    }

    /// Joue la donne jusqu'au bout, la plus petite carte légale à chaque fois, en
    /// vérifiant à chaque carte que les déductions de belote laissent possible la vraie
    /// répartition des mains.
    fn play_lowest_legal_checking_facts(state: &mut GameState) {
        while state.phase == Phase::Playing {
            let card = legal_plays(state).trailing_zeros() as Card;
            apply_play(state, card);
            assert!(belote_facts(state).allows(&state.hands), "{state:?}");
        }
    }

    /// T08 en TA : une belote par couleur, quatre chez le même joueur (80 points) ;
    /// la première carte d'une paire annonce, la seconde complète.
    #[test]
    fn all_trump_counts_one_belote_per_suit_even_in_one_hand() {
        let hands = four_pairs_hands();
        let mut state = make_playing_state(TRUMP_ALL, hands);
        state.ruleset = house_coinche();
        assert_eq!(state.current_player, 1);
        apply_play(&mut state, 4); // D♠ en entame
        assert_eq!(state.belote_in_suit(0), (1, 1), "belote à pique");
        for suit in 1..4 {
            assert_eq!(state.belote_in_suit(suit), (0, 0));
        }
        assert_eq!(state.belote, [0, 0], "la belote d'atout couleur ne sert pas en TA");
        play_lowest_legal_checking_facts(&mut state);
        for suit in 0..4 {
            assert_eq!(state.belote_in_suit(suit), (2, 1), "rebelote, couleur {suit}");
        }
        assert_eq!(state.belote, [0, 0]);
        assert_eq!(crate::scoring::DealOutcome::from_state(&state).belote, [0, 80]);
        assert_eq!(crate::scoring::final_belote(&hands, &[0; 4], TRUMP_ALL), [0, 80]);
    }

    /// T08 en SA : les mêmes paires ne valent rien.
    #[test]
    fn no_trump_counts_no_belote() {
        let hands = four_pairs_hands();
        let mut state = make_playing_state(TRUMP_NONE, hands);
        state.ruleset = house_coinche();
        play_lowest_legal_checking_facts(&mut state);
        for suit in 0..4 {
            assert_eq!(state.belote_in_suit(suit), (0, 0));
        }
        assert_eq!(state.belote, [0, 0]);
        assert_eq!(crate::scoring::DealOutcome::from_state(&state).belote, [0, 0]);
        assert_eq!(crate::scoring::final_belote(&hands, &[0; 4], TRUMP_NONE), [0, 0]);
    }

    /// Deux plis en TA : Est pose R♥ (belote à cœur), Sud pose R♦ sans annonce.
    /// Mains : Est D♠ R♠ D♥ R♥ 7♠ 8♠ 9♠ V♠ ; Sud R♦ 10♠ A♠ 7♥ 8♥ 9♥ V♥ 10♥ ;
    /// Ouest D♦ A♥ 7♦ 8♦ 9♦ V♦ 10♦ A♦ ; Nord les trèfles.
    fn all_trump_after_two_honours() -> GameState {
        let hands = [
            cards(&[24, 25, 26, 27, 28, 29, 30, 31]),
            cards(&[4, 5, 12, 13, 0, 1, 2, 3]),
            cards(&[21, 6, 7, 8, 9, 10, 11, 14]),
            cards(&[20, 15, 16, 17, 18, 19, 22, 23]),
        ];
        let mut state = make_playing_state(TRUMP_ALL, hands);
        state.ruleset = house_coinche();
        // Pli 1 : Est R♥ (belote), Sud 10♥, Ouest A♥ (monte), Nord défausse 7♣ ; Ouest gagne.
        // Pli 2 : Ouest 7♦, Nord 8♣, Est 7♠, Sud R♦ (fournit et monte, sans la Dame).
        for card in [13, 14, 15, 24, 16, 25, 0, 21] {
            assert_ne!(legal_plays(&state) & card_to_bit(card), 0, "{card} illégale");
            apply_play(&mut state, card);
        }
        state
    }

    /// Déductions en TA, couleur par couleur : l'annonce place la Dame de cœur chez
    /// Est ; le silence de Sud lui interdit la Dame de carreau. Rien sur pique, dont
    /// aucun honneur n'est tombé.
    #[test]
    fn belote_facts_work_suit_by_suit_in_all_trump() {
        let state = all_trump_after_two_honours();
        assert_eq!(state.belote_in_suit(1), (1, 1));
        assert_eq!(state.belote_in_suit(2), (0, 0));
        let facts = belote_facts(&state);
        let (qh, qd) = (card_to_bit(12), card_to_bit(20));
        assert_eq!(facts.held, [0, qh, 0, 0]);
        assert_eq!(facts.banned, [qh, 0, qh | qd, qh]);
        assert!(facts.allows(&state.hands));
    }

    /// En SA, un Roi posé sans la Dame n'apprend rien : il n'y a rien à annoncer.
    #[test]
    fn belote_facts_are_empty_in_no_trump() {
        let mut state = make_playing_state(
            TRUMP_NONE,
            [
                cards(&[0, 1, 2, 3, 6, 7, 14, 15]),
                cards(&[QS, KS, 8, 9, 10, 11, 12, 13]),
                cards(&[16, 17, 18, 19, 20, 21, 22, 23]),
                cards(&[24, 25, 26, 27, 28, 29, 30, 31]),
            ],
        );
        state.ruleset = house_coinche();
        apply_play(&mut state, KS);
        assert_eq!(state.belote_in_suit(0), (0, 0));
        assert!(belote_facts(&state).is_empty());
    }

    /// Donnes aléatoires en TA : à chaque carte, les déductions de belote sont
    /// compatibles avec les vraies mains.
    #[test]
    fn belote_facts_never_contradict_the_real_hands_in_all_trump() {
        let house = house_coinche();
        let mut seed = 0x7A03u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let mut facts_seen = 0;
        for _ in 0..2_000 {
            let mut deck: Vec<u8> = (0..32).collect();
            for k in (1..32).rev() {
                deck.swap(k, next() % (k + 1));
            }
            let hands = core::array::from_fn(|p| deck[p * 8..p * 8 + 8].iter().fold(0u32, |a, &c| a | 1 << c));
            let mut state = make_playing_state(TRUMP_ALL, hands);
            state.ruleset = house;
            while state.phase == Phase::Playing {
                let mask = legal_plays(&state);
                let card = (0..32u8).filter(|&c| mask >> c & 1 == 1).nth(next() % mask.count_ones() as usize).unwrap();
                apply_play(&mut state, card);
                let facts = belote_facts(&state);
                facts_seen += usize::from(!facts.is_empty());
                assert!(facts.allows(&state.hands), "{state:?}");
            }
        }
        assert!(facts_seen > 1000, "{facts_seen}");
    }

    /// TRU-07 : ce que la légalité TA/SA apprend à tous. En TA, fournir sous la plus forte
    /// carte de la couleur demandée dit « rien de plus fort dans cette couleur », puisqu'il
    /// fallait monter (§4) ; en SA, rien (pas d'obligation de monter). Dans les deux modes,
    /// défausser dit le vide dans la couleur demandée, et rien sur les autres couleurs.
    #[test]
    fn all_trump_and_no_trump_play_deductions() {
        let house = house_coinche();
        let deduce = |trump: u8, trick: &[Card], hand: &[Card], card: Card| {
            let mut state = south_to_play(trick, hand);
            state.ruleset = house;
            state.contract.trump = trump;
            assert_ne!(legal_plays(&state) & card_to_bit(card), 0, "coup illégal");
            play_deduction(&state, card)
        };
        let ceiling = |rank| PlayDeduction { lead_ceiling: Some(rank), ..PlayDeduction::default() };
        // TA, Ouest 9♠, Nord 7♠, Est 8♠ ; Sud fournit la D♠ : pas de V♠ (seul plus fort que le 9).
        assert_eq!(deduce(TRUMP_ALL, &[2, 0, 1], &[4, 5, 15], 4), ceiling(2));
        // TA, Est 10♦ ; Sud fournit le 7♦ faute de mieux : ni 9♦, ni V♦, ni A♦.
        assert_eq!(deduce(TRUMP_ALL, &[22], &[16, 12], 16), ceiling(6));
        assert_eq!(ceiling(6).absent_lead_ranks(), 0x8C);
        // TA, Sud monte : rien appris.
        assert_eq!(deduce(TRUMP_ALL, &[22], &[16, 18, 19, 23, 12], 19), PlayDeduction::default());
        // SA, Sud fournit sous le roi : rien appris.
        assert_eq!(deduce(TRUMP_NONE, &[13, 8, 9], &[15, 12, 5], 12), PlayDeduction::default());
        // Défausse : vide à cœur seulement.
        for trump in [TRUMP_ALL, TRUMP_NONE] {
            let void = PlayDeduction { voids: 1 << 1, ..PlayDeduction::default() };
            assert_eq!(deduce(trump, &[15, 8, 9], &[3, 18, 29], 3), void);
        }
        // L'entame n'apprend rien.
        let mut lead = make_playing_state(TRUMP_ALL, [0, cards(&[0, 5]), 0, 0]);
        lead.ruleset = house;
        assert_eq!(play_deduction(&lead, 0), PlayDeduction::default());
    }

    /// TRU-07 : en TA/SA, seule la couleur demandée mène le pli, dans l'ordre de l'atout en
    /// TA et l'ordre naturel en SA.
    #[test]
    fn lead_suit_leader_follows_all_trump_and_no_trump_order() {
        // Ouest entame le 10♥, Nord met le 9♥, Est défausse l'A♠.
        let mut state = south_to_play(&[14, 10, 7], &[8]);
        state.contract.trump = TRUMP_ALL;
        assert_eq!(lead_suit_leader(&state), 0, "TA : 9♥ > 10♥, l'A♠ ne coupe pas");
        state.contract.trump = TRUMP_NONE;
        assert_eq!(lead_suit_leader(&state), 3, "SA : 10♥ > 9♥");
    }
}
