//! Passe avant du réseau DMC du moteur (`dmc_net.rs`) sur des observations lues dans un
//! fichier : sert à vérifier qu'un export PyTorch donne, dans le moteur, les mêmes valeurs
//! qu'à l'entraînement (ML-01, `training/check_export.py`).
//!
//! ```text
//! dmc_forward <poids.bin> <cachée> <obs.f32>      # ancien format, forme devinée par la taille
//! dmc_forward <poids.bin> manifest <obs.f32>      # forme lue dans <poids.bin>.manifest (ML-02)
//! ```
//!
//! `obs.f32` : observations accolées, en f32 petit-boutiste. Sortie : une ligne JSON de 32
//! valeurs Q par observation.

use colver_core::dmc::dmc_net::DmcNet;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage : dmc_forward <poids.bin> <cachée|manifest> <obs.f32>");
        std::process::exit(2);
    }
    let mut net = if args[2] == "manifest" {
        let weights = colver_core::agent::models::dmc_weights(&args[1]).unwrap_or_else(|e| panic!("{e}"));
        weights.instantiate(false)
    } else {
        let hidden: usize = args[2].parse().expect("taille cachée");
        DmcNet::load_with_hidden(&args[1], hidden).unwrap_or_else(|e| panic!("{e}"))
    };
    let bytes = std::fs::read(&args[3]).expect("observations");
    let floats: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let dim = net.obs_dim();
    assert_eq!(floats.len() % dim, 0, "{} nombres pour des observations de {dim}", floats.len());
    for obs in floats.chunks_exact(dim) {
        let q = net.evaluate(obs);
        let items: Vec<String> = q.iter().map(|v| format!("{v:.7e}")).collect();
        println!("[{}]", items.join(", "));
    }
}
