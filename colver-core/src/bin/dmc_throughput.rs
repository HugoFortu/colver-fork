//! Débit des acteurs DMC (ML-01) : combien de décisions de jeu par seconde le moteur et le
//! réseau DMC (`dmc_net.rs`, inférence CPU) produisent sur `--threads` fils, pendant
//! `--seconds` secondes. Les poids sont aléatoires : seul le coût compte, pas le jeu.
//!
//! Les enchères se font au hasard (passe trois fois sur quatre) ; seules les cartes passent
//! par le réseau, comme pour l'acteur DMC. L'observation est celle de 415 nombres de
//! `upstream_legacy` : celle de tes règles (ML-02) aura une taille voisine, donc un coût voisin.
//!
//! Sortie : une ligne JSON.
//!
//! ```text
//! cargo run -p colver-core --release --bin dmc_throughput -- --threads 6 --seconds 60 --hidden 1024
//! ```

use std::time::{Duration, Instant};

use colver_core::bidding::{self, BID_PASS};
use colver_core::dmc::dmc_env::TrainingEnv;
use colver_core::dmc::dmc_net::DmcNet;
use colver_core::dmc::dmc_obs::OBS_DIM;
use colver_core::state::Phase;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

fn arg(args: &[String], name: &str, default: u64) -> u64 {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(|v| v.parse().unwrap_or_else(|_| panic!("{name} : entier attendu")))
        .unwrap_or(default)
}

fn random_net(hidden: usize, rng: &mut StdRng) -> DmcNet {
    let mut floats = Vec::new();
    for in_dim in [OBS_DIM, hidden, hidden] {
        floats.extend((0..in_dim * hidden).map(|_| rng.gen_range(-0.05..0.05f32)));
        floats.extend(std::iter::repeat(0.0).take(hidden)); // b
        floats.extend(std::iter::repeat(1.0).take(hidden)); // gamma
        floats.extend(std::iter::repeat(0.0).take(hidden)); // beta
    }
    floats.extend((0..hidden * 32).map(|_| rng.gen_range(-0.05..0.05f32)));
    floats.extend(std::iter::repeat(0.0).take(32));
    DmcNet::from_floats(&floats, hidden, OBS_DIM, false).expect("poids de la bonne taille")
}

/// Une boucle d'acteur : (décisions de jeu, donnes finies).
fn actor(seed: u64, hidden: usize, deadline: Instant) -> (u64, u64) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut net = random_net(hidden, &mut rng);
    let mut env = TrainingEnv::new(&mut rng);
    let mut obs = vec![0.0f32; OBS_DIM];
    let (mut decisions, mut deals) = (0u64, 0u64);
    while Instant::now() < deadline {
        // On regarde l'horloge toutes les donnes seulement.
        loop {
            let action = if env.state.phase == Phase::Bidding {
                let legal = bidding::legal_bids(&env.state) & !(1 << BID_PASS);
                if legal == 0 || rng.gen_bool(0.75) {
                    BID_PASS
                } else {
                    let bids: Vec<u8> = (0..64).filter(|b| legal & 1 << b != 0).collect();
                    bids[rng.gen_range(0..bids.len())]
                }
            } else {
                env.write_obs(&mut obs, 0);
                let legal = env.state.legal_actions() as u32;
                decisions += 1;
                if rng.gen_bool(0.05) {
                    let cards: Vec<u8> = (0..32).filter(|c| legal & 1 << c != 0).collect();
                    cards[rng.gen_range(0..cards.len())]
                } else {
                    net.best_action(&obs, legal).0
                }
            };
            if env.step(action).0 {
                break;
            }
        }
        deals += 1;
        env.reset(&mut rng);
    }
    (decisions, deals)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let threads = arg(&args, "--threads", 6) as usize;
    let seconds = arg(&args, "--seconds", 30);
    let hidden = arg(&args, "--hidden", 1024) as usize;
    let seed = arg(&args, "--seed", 2026);
    let start = Instant::now();
    let deadline = start + Duration::from_secs(seconds);
    let results: Vec<(u64, u64)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| scope.spawn(move || actor(seed.wrapping_add(t as u64 * 7919), hidden, deadline)))
            .collect();
        handles.into_iter().map(|h| h.join().expect("acteur")).collect()
    });
    let elapsed = start.elapsed().as_secs_f64();
    let decisions: u64 = results.iter().map(|r| r.0).sum();
    let deals: u64 = results.iter().map(|r| r.1).sum();
    println!(
        "{{\"bench\": \"dmc_actors\", \"threads\": {threads}, \"hidden\": {hidden}, \"obs_dim\": {OBS_DIM}, \
         \"seconds\": {elapsed:.1}, \"decisions\": {decisions}, \"deals\": {deals}, \
         \"decisions_per_sec\": {:.0}, \"deals_per_sec\": {:.1}}}",
        decisions as f64 / elapsed,
        deals as f64 / elapsed
    );
}
