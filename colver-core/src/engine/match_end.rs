//! Fin de match (`docs/rules/house-rules.md` §7.4, ticket RUL-03).
//!
//! La règle est portée par le profil ([`MatchEnd`] de `Ruleset::match_end`) : une
//! cible et un départage. Le match se termine à la fin d'une donne, dès qu'un camp
//! atteint ou dépasse la cible. Si les deux la franchissent sur la même donne, le
//! plus haut total gagne. À égalité :
//! - `upstream_legacy` : Nord-Sud (comportement historique de `game_loop::play_match`) ;
//! - profils maison : le vainqueur de la dernière donne ([`deal_winner`], ARB-09).
//!
//! Une donne passée marque 0-0 : elle ne change aucun total, donc ne termine jamais
//! un match à elle seule.
//!
//! Disponible sans la feature `rand`, pour que la session et la boucle de match
//! (`game_loop`) appliquent la même règle.

use crate::ruleset::{MatchEnd, Ruleset, TieBreak};

/// Score cumulé à atteindre pour gagner un match sous `upstream_legacy`.
pub const MATCH_TARGET: i32 = 2000;

/// Équipe gagnante (`0` = N-S, `1` = E-O) d'un match `upstream_legacy` terminé,
/// sinon `None`. Voir [`match_result`] pour les autres profils.
pub fn match_winner(scores: [i32; 2]) -> Option<u8> {
    // Le départage Nord-Sud ne lit pas la dernière donne.
    match_result(Ruleset::UPSTREAM_LEGACY.match_end(), scores, 0)
}

/// Le match est-il terminé ? Un camp a atteint la cible.
pub fn match_over(end: MatchEnd, scores: [i32; 2]) -> bool {
    let target = i32::from(end.target);
    scores[0] >= target || scores[1] >= target
}

/// Équipe gagnante si le match est terminé, sinon `None`.
///
/// `last_deal_winner` : vainqueur de la donne qui vient d'être marquée
/// ([`deal_winner`]). Il ne sert qu'à départager une égalité sous
/// [`TieBreak::LastDealWinner`].
pub fn match_result(end: MatchEnd, scores: [i32; 2], last_deal_winner: u8) -> Option<u8> {
    let target = i32::from(end.target);
    let [ns, ew] = scores;
    match (ns >= target, ew >= target) {
        (false, false) => None,
        (true, false) => Some(0),
        (false, true) => Some(1),
        (true, true) if ns != ew => Some(if ns > ew { 0 } else { 1 }),
        (true, true) => Some(match end.tie_break {
            TieBreak::NorthSouth => 0,
            TieBreak::LastDealWinner => last_deal_winner,
        }),
    }
}

/// Vainqueur d'une donne marquée (ARB-09) : le camp qui a le plus de points
/// crédités ; à égalité, le preneur s'il a réussi son contrat, la défense s'il a chuté.
///
/// `credited` : points crédités par camp ; `taker` : camp preneur ; `made` : critère
/// de réussite du contrat (`ScoreBreakdown::made`).
pub fn deal_winner(credited: [i32; 2], taker: u8, made: bool) -> u8 {
    if credited[0] != credited[1] {
        return if credited[0] > credited[1] { 0 } else { 1 };
    }
    if made {
        taker
    } else {
        1 - taker
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_winner_follows_upstream_legacy() {
        assert_eq!(match_winner([0, 0]), None);
        assert_eq!(match_winner([1999, 1999]), None);
        assert_eq!(match_winner([2000, 1999]), Some(0));
        assert_eq!(match_winner([1500, 2000]), Some(1));
        assert_eq!(match_winner([2162, 2010]), Some(0));
        assert_eq!(match_winner([2010, 2162]), Some(1));
        // Égalité au-delà de la cible : N-S, comme dans play_match.
        assert_eq!(match_winner([2100, 2100]), Some(0));
    }

    use crate::ruleset::{MatchEnd, Ruleset, TieBreak, HOUSE_TARGETS};

    fn house(target: u16) -> MatchEnd {
        MatchEnd {
            target,
            tie_break: TieBreak::LastDealWinner,
        }
    }

    /// Le profil historique, par la règle générale : exactement `match_winner`,
    /// quel que soit le vainqueur de la dernière donne.
    #[test]
    fn upstream_legacy_end_is_unchanged() {
        let legacy = Ruleset::UPSTREAM_LEGACY.match_end();
        for ns in (0..2600).step_by(50) {
            for ew in (0..2600).step_by(50) {
                for last in 0..2u8 {
                    assert_eq!(match_result(legacy, [ns, ew], last), match_winner([ns, ew]), "{ns}-{ew}");
                }
                assert_eq!(match_over(legacy, [ns, ew]), match_winner([ns, ew]).is_some());
            }
        }
    }

    /// T11 : cible du profil, atteinte ou dépassée à la fin d'une donne.
    #[test]
    fn house_target_is_the_one_of_the_ruleset() {
        for target in HOUSE_TARGETS {
            let t = i32::from(target);
            let end = house(target);
            assert_eq!(match_result(end, [t - 1, t - 1], 0), None);
            assert!(!match_over(end, [t - 1, 0]));
            assert_eq!(match_result(end, [t, t - 1], 1), Some(0), "atteindre suffit");
            assert_eq!(match_result(end, [0, t + 300], 0), Some(1));
            assert!(match_over(end, [0, t]));
        }
    }

    /// Franchissement simultané : le plus haut total gagne, sans regarder la dernière donne.
    #[test]
    fn simultaneous_crossing_goes_to_the_higher_total() {
        let end = house(1000);
        for last in 0..2u8 {
            assert_eq!(match_result(end, [1162, 1010], last), Some(0));
            assert_eq!(match_result(end, [1010, 1162], last), Some(1));
        }
    }

    /// Égalité au-dessus de la cible : le vainqueur de la dernière donne (ARB-09),
    /// et plus de biais Nord-Sud.
    #[test]
    fn house_tie_goes_to_the_last_deal_winner() {
        let end = house(1000);
        assert_eq!(match_result(end, [1100, 1100], 0), Some(0));
        assert_eq!(match_result(end, [1100, 1100], 1), Some(1));
        // Symétrie : échanger les camps échange le vainqueur, pour toute paire de scores.
        for a in (900..1300).step_by(25) {
            for b in (900..1300).step_by(25) {
                for last in 0..2u8 {
                    let w = match_result(end, [a, b], last);
                    assert_eq!(match_result(end, [b, a], 1 - last), w.map(|t| 1 - t), "{a}-{b}");
                }
            }
        }
    }

    /// Vainqueur d'une donne : le plus de points crédités ; à égalité, le preneur
    /// s'il a réussi, la défense s'il a chuté (ARB-09).
    #[test]
    fn deal_winner_follows_arb_09() {
        for taker in 0..2u8 {
            for made in [false, true] {
                assert_eq!(deal_winner([162, 80], taker, made), 0);
                assert_eq!(deal_winner([0, 262], taker, made), 1);
                let tie = if made { taker } else { 1 - taker };
                assert_eq!(deal_winner([91, 91], taker, made), tie, "preneur {taker}, réussi {made}");
            }
        }
    }
}
