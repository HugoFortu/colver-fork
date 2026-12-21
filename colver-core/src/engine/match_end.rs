//! Fin de match du profil `upstream_legacy` (docs/RULES.md, « Match »).
//!
//! Disponible sans la feature `rand`, pour que la session et la boucle de match
//! (`game_loop`) appliquent la même règle. RUL-03 la rendra configurable par profil.

/// Score cumulé à atteindre pour gagner un match.
pub const MATCH_TARGET: i32 = 2000;

/// Équipe gagnante (`0` = N-S, `1` = E-O) si le match est terminé, sinon `None`.
///
/// Le match se termine dès qu'une équipe atteint [`MATCH_TARGET`]. Les deux camps
/// peuvent franchir la cible sur la même donne : le total le plus élevé gagne, et
/// N-S gagne en cas d'égalité (comportement historique de `game_loop::play_match`).
/// Une donne passée marque 0-0 et ne termine jamais un match à elle seule.
pub fn match_winner(scores: [i32; 2]) -> Option<u8> {
    let [ns, ew] = scores;
    match (ns >= MATCH_TARGET, ew >= MATCH_TARGET) {
        (false, false) => None,
        (true, false) => Some(0),
        (false, true) => Some(1),
        (true, true) => Some(if ns >= ew { 0 } else { 1 }),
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
}
