//! ML-02 : des poids accompagnés d'un manifeste se chargent sans rien deviner, et seulement
//! sous les profils qu'ils couvrent ; un bot DMC qui lit l'observation `play_v2` joue des
//! donnes entières sous tes règles sans coup illégal. Poids aléatoires : seul le branchement
//! est vérifié, pas la force.

use colver_core::agent::{AgentSpec, MatchContext, Player};
use colver_core::game_loop::play_deal;
use colver_core::ml::manifest::{self, Architecture, Manifest};
use colver_core::ml::schema::{PLAY_CARDS, PLAY_OBS_V2};
use colver_core::ruleset::{DealPolicy, Profile, RulesetId};
use colver_core::state::GameState;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

const HIDDEN: usize = 16;

/// Écrit des poids aléatoires et, si `covers` n'est pas vide, leur manifeste. Renvoie le chemin.
fn write_model(name: &str, covers: &[Profile]) -> String {
    let path = std::env::temp_dir().join(format!("colver_ml02_{}_{name}.bin", std::process::id()));
    let path = path.to_str().unwrap().to_string();
    let mut rng = StdRng::seed_from_u64(0x3102);
    let n = Architecture::DmcMlp.floats(PLAY_OBS_V2.dim, HIDDEN, 32);
    let bytes: Vec<u8> = (0..n).flat_map(|_| rng.gen_range(-0.1f32..0.1).to_le_bytes()).collect();
    std::fs::write(&path, &bytes).unwrap();
    let _ = std::fs::remove_file(manifest::path_for(&path));
    if !covers.is_empty() {
        let m = Manifest::describe("dmc_play", Architecture::DmcMlp, HIDDEN, PLAY_OBS_V2, PLAY_CARDS, covers.to_vec(), &bytes, "test", "MIT");
        std::fs::write(manifest::path_for(&path), m.format()).unwrap();
    }
    path
}

fn spec_for(path: &str, profiles: &str) -> Result<AgentSpec, String> {
    AgentSpec::from_toml_str(&format!(
        "profiles = \"{profiles}\"\n[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"dmc\"\nmodel = \"{path}\"\n"
    ))
    .map_err(|e| e.to_string())
}

fn spec(path: &str) -> AgentSpec {
    spec_for(path, "house_coinche, house_classic, house_classic_announcements").unwrap()
}

#[test]
fn a_manifest_opens_exactly_the_profiles_it_covers() {
    let path = write_model("covers", &[Profile::HouseCoinche, Profile::HouseClassic]);
    let s = spec_for(&path, "house_coinche, house_classic").unwrap();
    assert!(s.check_profile(Profile::HouseCoinche).is_ok());
    assert!(s.check_profile(Profile::HouseClassic).is_ok());
    assert!(s.check_all_or_no_trump().is_ok());
    // Déclarer un profil que le manifeste ne couvre pas : refusé dès la lecture de la spec.
    let err = spec_for(&path, "house_coinche, house_classic_announcements").unwrap_err();
    assert!(err.contains("does not cover house_classic_announcements"), "{err}");

    // Sans manifeste : un ancien format, entraîné sous upstream_legacy, refusé comme avant.
    let bare = write_model("bare", &[]);
    let err = spec_for(&bare, "house_coinche").unwrap_err();
    assert!(err.contains("no manifest"), "{err}");
    assert!(spec_for(&bare, "upstream_legacy").is_ok(), "sous upstream_legacy, rien ne change");
    let only_classic = write_model("classic", &[Profile::HouseClassic]);
    let s = spec_for(&only_classic, "house_classic").unwrap();
    assert!(s.check_all_or_no_trump().is_err(), "TA/SA : seule la coinche en a");
}

#[test]
fn weights_that_do_not_match_their_manifest_are_refused_at_load() {
    let path = write_model("tampered", &[Profile::HouseCoinche, Profile::HouseClassic, Profile::HouseClassicAnnouncements]);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[1000] ^= 0x40;
    std::fs::write(&path, &bytes).unwrap();
    let err = spec(&path).build(0).err().expect("poids abîmés refusés").to_string();
    assert!(err.contains("empreinte"), "{err}");
}

#[test]
fn a_play_v2_bot_plays_whole_deals_under_your_rules() {
    let path = write_model("play", &[Profile::HouseCoinche, Profile::HouseClassic, Profile::HouseClassicAnnouncements]);
    let s = spec(&path);
    let mut rng = StdRng::seed_from_u64(0x3102_0001);
    let mut played = 0;
    for raw in [8u8, 15, 24, 33] {
        let ruleset = RulesetId::from_raw(raw);
        for i in 0..25 {
            let dealer = (i % 4) as u8;
            let mut state = if ruleset.rules().unwrap().deal == DealPolicy::TurnUp {
                colver_core::classic::deal_random_turn_up(dealer, ruleset, &mut rng)
            } else {
                let mut st = GameState::deal_random(dealer, &mut rng);
                st.ruleset = ruleset;
                st
            };
            let mut players: [Box<dyn Player>; 4] = core::array::from_fn(|seat| s.build(seat as u8).unwrap());
            let mut ctx = MatchContext::new(dealer);
            play_deal(&mut state, &mut players, &mut ctx).unwrap_or_else(|e| panic!("règles {raw} : {e}"));
            assert!(state.is_terminal());
            played += usize::from(state.contract.value != 0);
        }
    }
    assert!(played > 50, "{played} donnes jouées seulement");
}
