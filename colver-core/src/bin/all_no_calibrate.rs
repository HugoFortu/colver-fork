//! Calibration des enchères TA/SA (TRU-06) sur le double-dummy.
//!
//! Pour chaque donne aléatoire et chaque joueur, trois évaluations de sa main :
//! - couleur : `best_trump` (l'évaluation des enchérisseurs historiques) et les points DD de
//!   son camp à cet atout ;
//! - tout-atout : `evaluate_all_trump` et les points DD de son camp en TA ;
//! - sans-atout : `evaluate_no_trump` et les points DD de son camp en SA.
//!
//! Le taux de réussite des seuils couleur (`score_to_bid_value`) sert de référence : pour
//! chaque montant, le seuil TA (ou SA) suggéré est le plus petit score dont la tranche (même largeur que la
//! tranche couleur) atteint le taux de « DD ≥ montant » de la couleur au même montant.
//!
//! Usage : `cargo run -p colver-core --bin all_no_calibrate --release -- [donnes] [graine]`
//! (défaut : 3000 donnes, graine 1).

use colver_core::bid_eval::all_or_no_trump::{evaluate_all_trump, evaluate_no_trump};
use colver_core::bid_eval::{best_trump, evaluate_for_trump};
use colver_core::card::*;
use colver_core::solver::{new_tt_buffer, solve_for_trump_reuse_tt};
use colver_core::state::{GameState, TRUMP_ALL, TRUMP_NONE};
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::time::Instant;

/// Seuils couleur de `score_to_bid_value` : (score minimal, montant en points).
const COLOUR: [(u16, u16); 6] = [(10, 80), (14, 90), (17, 100), (20, 110), (23, 120), (26, 130)];

fn main() {
    let mut args = std::env::args().skip(1);
    let deals: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let seed: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut rng = StdRng::seed_from_u64(seed);
    let mut tt = new_tt_buffer();
    // (score, points DD du camp) par mode : couleur, TA, SA.
    let mut data: [Vec<(u16, u16)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let start = Instant::now();
    for _ in 0..deals {
        let hands = GameState::deal_random(0, &mut rng).hands;
        let dd = [0u8, 1, 2, 3].map(|t| solve_for_trump_reuse_tt(hands, 0, t, &mut tt));
        let ta = solve_for_trump_reuse_tt(hands, 0, TRUMP_ALL, &mut tt);
        let sa = solve_for_trump_reuse_tt(hands, 0, TRUMP_NONE, &mut tt);
        for player in 0..4usize {
            let hand = hands[player];
            let team = player % 2;
            let (suit, score) = best_trump(hand);
            debug_assert_eq!(score, evaluate_for_trump(hand, suit));
            data[0].push((score, u16::from(dd[suit as usize][team])));
            data[1].push((evaluate_all_trump(hand), u16::from(ta[team])));
            data[2].push((evaluate_no_trump(hand), u16::from(sa[team])));
        }
    }
    println!("{deals} donnes, graine {seed}, {:.1} s", start.elapsed().as_secs_f64());

    let rate = |d: &[(u16, u16)], lo: u16, hi: u16, target: u16| {
        let band: Vec<_> = d.iter().filter(|&&(s, _)| s >= lo && s < hi).collect();
        let ok = band.iter().filter(|&&&(_, p)| p >= target).count();
        (band.len(), if band.is_empty() { 0.0 } else { ok as f64 / band.len() as f64 })
    };

    for (name, d) in ["couleur", "tout-atout", "sans-atout"].iter().zip(&data) {
        println!("\n== {name} : score → points DD du camp ==");
        println!("{:>6} {:>6} {:>6} | {:>5} {:>5} {:>5} {:>5} {:>5} {:>5}", "score", "n", "moy", "≥80", "≥90", "≥100", "≥110", "≥120", "≥130");
        let max = d.iter().map(|&(s, _)| s).max().unwrap_or(0);
        for lo in (0..=max).step_by(2) {
            let band: Vec<u16> = d.iter().filter(|&&(s, _)| s >= lo && s < lo + 2).map(|&(_, p)| p).collect();
            if band.len() < 20 {
                continue;
            }
            let mean = band.iter().map(|&p| f64::from(p)).sum::<f64>() / band.len() as f64;
            let pct = |t: u16| 100.0 * band.iter().filter(|&&p| p >= t).count() as f64 / band.len() as f64;
            println!(
                "{:>3}-{:<2} {:>6} {:>6.1} | {:>5.1} {:>5.1} {:>5.1} {:>5.1} {:>5.1} {:>5.1}",
                lo, lo + 1, band.len(), mean, pct(80), pct(90), pct(100), pct(110), pct(120), pct(130)
            );
        }
    }

    println!("\n== Seuils suggérés (taux de réussite de la couleur au même montant) ==");
    for (i, &(lo, target)) in COLOUR.iter().enumerate() {
        let hi = COLOUR.get(i + 1).map_or(u16::MAX, |&(s, _)| s);
        let (n, reference) = rate(&data[0], lo, hi, target);
        // Même largeur de tranche que la couleur (3 points au-delà du dernier seuil).
        let width = if hi == u16::MAX { 3 } else { hi - lo };
        let suggest = |d: &[(u16, u16)]| {
            (0..80u16).find(|&s| {
                let (n, r) = rate(d, s, s + width, target);
                n >= 30 && r >= reference
            })
        };
        println!(
            "{target:>4} : couleur score {lo}–{} (n = {n}) réussit à {:.1} % → TA ≥ {:?}, SA ≥ {:?}",
            hi.saturating_sub(1),
            100.0 * reference,
            suggest(&data[1]),
            suggest(&data[2]),
        );
    }
}
