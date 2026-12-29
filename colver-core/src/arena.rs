//! Arène appariée par profil (AGT-01, cahier des charges AI-04).
//!
//! Deux bots jouent les **mêmes donnes** sous les mêmes règles, chacun à son tour en N-S
//! puis en E-O : la chance de la distribution s'annule entre les deux tables, et ce qui
//! reste est l'écart de jeu. Trois garanties, vérifiées à chaque décision :
//!
//! - **aucune fuite** : un joueur ne reçoit que [`masked_view`], la position qu'il a le
//!   droit de connaître (sa main, l'information publique, une répartition canonique des
//!   cartes qu'il ne voit pas) ;
//! - **aucune action illégale acceptée** : chaque action est comparée au masque du moteur ;
//!   une action illégale, une erreur ou une panique est comptée comme faute et remplacée
//!   par la première action légale, pour que la mesure aille au bout et le dise ;
//! - **reproductible** : les donnes et les graines des joueurs ne dépendent que de la graine
//!   de départ et du numéro de la donne, pas du nombre de fils.
//!
//! Le binaire `arena` (`paired`) en est l'interface ; ce module ne lit ni n'écrit aucun
//! fichier.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use rand::rngs::StdRng;
use rand::SeedableRng;

use crate::agent::{masked_view, AgentError, AgentSpec, MatchContext, Player};
use crate::ruleset::Ruleset;
use crate::state::{GameState, Phase};

/// Ce qui a empêché un joueur de rendre une action acceptable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Action hors du masque légal du moteur.
    Illegal { seat: u8, action: u8 },
    /// Le joueur a rendu une erreur.
    Error { seat: u8, message: String },
    /// Le joueur a paniqué.
    Panic { seat: u8 },
}

impl Fault {
    pub fn seat(&self) -> u8 {
        match self {
            Fault::Illegal { seat, .. } | Fault::Error { seat, .. } | Fault::Panic { seat } => *seat,
        }
    }
}

/// Une décision : qui, dans quelle phase, en combien de temps.
#[derive(Clone, Copy, Debug)]
pub struct DecisionLog {
    pub seat: u8,
    pub bidding: bool,
    /// Une seule action légale : le joueur a été appelé quand même.
    pub forced: bool,
    pub micros: u64,
}

/// Une donne jouée à une table.
#[derive(Clone, Debug)]
pub struct DealRun {
    /// Points marqués `[N-S, E-O]` selon la politique de score du profil.
    pub score: [i32; 2],
    pub passed_out: bool,
    /// Camp preneur et réussite du contrat, si la donne a été jouée.
    pub contract: Option<(u8, bool)>,
    /// Atout du contrat (0–3, `TRUMP_ALL`, `TRUMP_NONE`), si la donne a été jouée.
    pub trump: Option<u8>,
    pub decisions: Vec<DecisionLog>,
    pub faults: Vec<Fault>,
}

/// Joue une donne jusqu'au bout. Chaque joueur reçoit la position masquée pour son siège,
/// à la décision comme à l'observation (toutes les actions, y compris les siennes).
pub fn play_deal_hidden(
    state: &mut GameState,
    players: &mut [Box<dyn Player>; 4],
    ctx: &mut MatchContext,
) -> DealRun {
    ctx.reset_deal(state.dealer);
    crate::game_loop::init_players(players, state, |s, seat| masked_view(s, seat, None));
    let mut decisions = Vec::new();
    let mut faults = Vec::new();
    while !state.is_terminal() {
        if crate::game_loop::declare_for_the_player(state) {
            continue;
        }
        let seat = state.current_player();
        let before = *state;
        // Enchères ou prise de la classique : une parole, pas une carte.
        let bidding = matches!(before.phase, Phase::Bidding | Phase::Taking);
        // Enchères au schéma v2 (TA, SA, générale, TRU-06) ; cartes en 32 bits.
        let legal = if before.phase == Phase::Bidding {
            crate::bid_schema::legal_bid_mask(&before).0
        } else {
            u128::from(before.legal_actions())
        };
        let view = masked_view(&before, seat, None);
        let started = Instant::now();
        let answer = catch_unwind(AssertUnwindSafe(|| players[seat as usize].action(&view, ctx)));
        let micros = started.elapsed().as_micros() as u64;
        let first_legal = legal.trailing_zeros() as u8;
        let action = match answer {
            Ok(Ok(a)) if a < 128 && legal >> a & 1 == 1 => a,
            Ok(Ok(a)) => {
                faults.push(Fault::Illegal { seat, action: a });
                first_legal
            }
            Ok(Err(e)) => {
                faults.push(Fault::Error { seat, message: e.to_string() });
                first_legal
            }
            Err(_) => {
                faults.push(Fault::Panic { seat });
                first_legal
            }
        };
        decisions.push(DecisionLog { seat, bidding, forced: legal.count_ones() == 1, micros });
        if before.phase != Phase::Taking {
            for (s, p) in players.iter_mut().enumerate() {
                let forced = (!bidding && s as u8 != seat).then_some((seat, action));
                p.observe(&masked_view(&before, s as u8, forced), seat, action);
            }
        }
        ctx.track(&before, action);
        crate::bid_schema::step_v2(state, action).expect("action vérifiée contre le masque");
        // Classique : les joueurs commencent la donne une fois la prise faite (CLA-03).
        if crate::game_loop::take_completed(&before, state) {
            crate::game_loop::init_players(players, state, |s, seat| masked_view(s, seat, None));
        }
    }
    let passed_out = state.contract.value == 0;
    let score = state.deal_score();
    let contract = if passed_out {
        None
    } else {
        state.deal_breakdown().ok().map(|b| (state.contract.team, b.made))
    };
    DealRun {
        score: [i32::from(score.scores[0]), i32::from(score.scores[1])],
        passed_out,
        contract,
        trump: (!passed_out).then_some(state.contract.trump),
        decisions,
        faults,
    }
}

/// Paramètres d'une série de donnes appariées.
#[derive(Clone, Debug)]
pub struct PairedConfig {
    pub ruleset: Ruleset,
    pub deals: u32,
    pub seed: u64,
    pub threads: usize,
}

/// Une donne et ses deux tables : A en N-S puis A en E-O.
#[derive(Clone, Debug)]
pub struct PairedDeal {
    pub index: u32,
    /// Table 1 : A en N-S. Table 2 : B en N-S.
    pub tables: [DealRun; 2],
}

impl PairedDeal {
    /// Avance de A sur B, en points marqués, sommée sur les deux tables.
    pub fn a_margin(&self) -> i32 {
        let [t1, t2] = &self.tables;
        (t1.score[0] - t1.score[1]) + (t2.score[1] - t2.score[0])
    }
}

/// Mesures d'un bot sur toute la série.
#[derive(Clone, Debug, Default)]
pub struct BotStats {
    pub name: String,
    pub bid_micros: Vec<u64>,
    pub play_micros: Vec<u64>,
    pub faults: Vec<Fault>,
    pub contracts: u32,
    pub made: u32,
    /// Contrats pris et réussis par mode : `[couleur, TA, SA]` (TRU-06).
    pub by_mode: [(u32, u32); 3],
}

/// Rang du mode d'un atout dans `BotStats::by_mode` : couleur 0, TA 1, SA 2.
fn mode_rank(trump: u8) -> usize {
    match trump {
        crate::state::TRUMP_ALL => 1,
        crate::state::TRUMP_NONE => 2,
        _ => 0,
    }
}

/// Résultat d'une série appariée.
#[derive(Clone, Debug)]
pub struct PairedReport {
    pub profile: String,
    pub ruleset_id: u8,
    pub seed: u64,
    pub deals: Vec<PairedDeal>,
    pub a: BotStats,
    pub b: BotStats,
}

/// Graine de la donne `index` (SplitMix64) : indépendante du nombre de fils.
fn mix(seed: u64, index: u64) -> u64 {
    let mut z = seed ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// La donne `index` de la série : mêmes mains et même donneur aux deux tables.
pub fn paired_deal_state(config: &PairedConfig, index: u32) -> GameState {
    let mut rng = StdRng::seed_from_u64(mix(config.seed, u64::from(index)));
    let dealer = (index % 4) as u8;
    // Belote classique : cinq cartes, la retourne et le talon (CLA-03).
    if config.ruleset.rules().deal == crate::ruleset::DealPolicy::TurnUp {
        return crate::classic::deal_random_turn_up(dealer, config.ruleset.id(), &mut rng);
    }
    let mut state = GameState::deal_random(dealer, &mut rng);
    state.ruleset = config.ruleset.id();
    state
}

fn seat(ns: &AgentSpec, ew: &AgentSpec, seed: u64) -> Result<[Box<dyn Player>; 4], AgentError> {
    let build = |spec: &AgentSpec, s: u8| {
        let mut spec = spec.clone();
        spec.seed = seed;
        spec.build(s)
    };
    Ok([build(ns, 0)?, build(ew, 1)?, build(ns, 2)?, build(ew, 3)?])
}

fn play_pair(a: &AgentSpec, b: &AgentSpec, config: &PairedConfig, index: u32) -> Result<PairedDeal, AgentError> {
    let start = paired_deal_state(config, index);
    let mut tables = Vec::with_capacity(2);
    for (table, (ns, ew)) in [(a, b), (b, a)].into_iter().enumerate() {
        let game_seed = mix(config.seed ^ 0xA2E4A, u64::from(index) * 2 + table as u64);
        let mut players = seat(ns, ew, game_seed)?;
        let mut state = start;
        let mut ctx = MatchContext::new(state.dealer);
        tables.push(play_deal_hidden(&mut state, &mut players, &mut ctx));
    }
    let [t1, t2]: [DealRun; 2] = tables.try_into().expect("deux tables");
    Ok(PairedDeal { index, tables: [t1, t2] })
}

/// Joue `config.deals` donnes appariées entre A et B. Refuse un bot qui ne déclare pas le
/// profil, ou qui charge un modèle hors `upstream_legacy` ([`AgentSpec::check_profile`]).
pub fn run_paired(a: &AgentSpec, b: &AgentSpec, config: &PairedConfig) -> Result<PairedReport, AgentError> {
    let profile = config.ruleset.profile();
    a.check_profile(profile)?;
    b.check_profile(profile)?;
    let next = AtomicUsize::new(0);
    let threads = config.threads.max(1);
    let mut deals: Vec<PairedDeal> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= config.deals as usize {
                            return Ok(out);
                        }
                        out.push(play_pair(a, b, config, i as u32)?);
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("fil de l'arène"))
            .collect::<Result<Vec<Vec<_>>, AgentError>>()
            .map(|v| v.into_iter().flatten().collect())
    })?;
    deals.sort_by_key(|d| d.index);

    let mut stats = [
        BotStats { name: a.name.clone(), ..BotStats::default() },
        BotStats { name: b.name.clone(), ..BotStats::default() },
    ];
    for deal in &deals {
        for (table, run) in deal.tables.iter().enumerate() {
            // Table 1 : A en N-S (camp 0). Table 2 : B en N-S.
            let bot_of_team = |team: u8| usize::from(team) ^ table;
            for d in &run.decisions {
                let st = &mut stats[bot_of_team(d.seat % 2)];
                if d.bidding { &mut st.bid_micros } else { &mut st.play_micros }.push(d.micros);
            }
            for f in &run.faults {
                stats[bot_of_team(f.seat() % 2)].faults.push(f.clone());
            }
            if let Some((team, made)) = run.contract {
                let st = &mut stats[bot_of_team(team)];
                st.contracts += 1;
                st.made += u32::from(made);
                if let Some(trump) = run.trump {
                    let m = &mut st.by_mode[mode_rank(trump)];
                    m.0 += 1;
                    m.1 += u32::from(made);
                }
            }
        }
    }
    let [sa, sb] = stats;
    Ok(PairedReport {
        profile: profile.name().to_string(),
        ruleset_id: config.ruleset.id().as_u8(),
        seed: config.seed,
        deals,
        a: sa,
        b: sb,
    })
}

/// Centile par rang le plus proche, `q` dans [0, 1]. `None` sur une liste vide.
pub fn percentile(values: &[u64], q: f64) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_unstable();
    let rank = ((q * v.len() as f64).ceil() as usize).clamp(1, v.len());
    Some(v[rank - 1])
}

impl PairedReport {
    /// Avance moyenne de A par donne (moyenne des deux tables), et demi-largeur de
    /// l'intervalle de confiance à 95 % (approximation normale, écart-type empirique
    /// des donnes appariées).
    pub fn a_advantage(&self) -> (f64, f64) {
        let n = self.deals.len() as f64;
        if n < 2.0 {
            return (self.deals.first().map_or(0.0, |d| d.a_margin() as f64 / 2.0), f64::INFINITY);
        }
        let per_deal: Vec<f64> = self.deals.iter().map(|d| d.a_margin() as f64 / 2.0).collect();
        let mean = per_deal.iter().sum::<f64>() / n;
        let var = per_deal.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
        (mean, 1.96 * (var / n).sqrt())
    }

    /// Donnes appariées gagnées par A, par B, et égales.
    pub fn pair_wins(&self) -> (usize, usize, usize) {
        let (mut a, mut b, mut tie) = (0, 0, 0);
        for d in &self.deals {
            match d.a_margin().signum() {
                1 => a += 1,
                -1 => b += 1,
                _ => tie += 1,
            }
        }
        (a, b, tie)
    }

    /// Tables où la donne a été passée (sur `2 × deals`).
    pub fn passed_out(&self) -> usize {
        self.deals.iter().flat_map(|d| &d.tables).filter(|t| t.passed_out).count()
    }

    /// Rapport lisible, en français.
    pub fn summary(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let (mean, half) = self.a_advantage();
        let (wa, wb, tie) = self.pair_wins();
        let _ = writeln!(s, "Profil {} (règles {}), graine {}, {} donnes appariées ({} tables, {} passées)",
            self.profile, self.ruleset_id, self.seed, self.deals.len(), 2 * self.deals.len(), self.passed_out());
        let _ = writeln!(s, "Avance de {} sur {} : {:+.1} points par donne, IC 95 % [{:+.1} ; {:+.1}]",
            self.a.name, self.b.name, mean, mean - half, mean + half);
        let _ = writeln!(s, "Donnes appariées gagnées : {} {}, {} {}, égales {}", self.a.name, wa, self.b.name, wb, tie);
        for st in [&self.a, &self.b] {
            let ms = |v: &[u64], q| percentile(v, q).map_or("-".to_string(), |x| format!("{:.1}", x as f64 / 1000.0));
            let rate = if st.contracts > 0 { 100.0 * st.made as f64 / st.contracts as f64 } else { 0.0 };
            let _ = writeln!(s, "{} : contrats {} (réussis {:.1} %), fautes {}, enchère ms p50/p95/p99 {}/{}/{}, jeu ms p50/p95/p99 {}/{}/{}",
                st.name, st.contracts, rate, st.faults.len(),
                ms(&st.bid_micros, 0.50), ms(&st.bid_micros, 0.95), ms(&st.bid_micros, 0.99),
                ms(&st.play_micros, 0.50), ms(&st.play_micros, 0.95), ms(&st.play_micros, 0.99));
            if st.by_mode[1].0 + st.by_mode[2].0 > 0 {
                let pct = |(n, m): (u32, u32)| if n > 0 { 100.0 * m as f64 / n as f64 } else { 0.0 };
                let _ = writeln!(s, "{} par mode : couleur {} ({:.1} %), TA {} ({:.1} %), SA {} ({:.1} %)",
                    st.name, st.by_mode[0].0, pct(st.by_mode[0]), st.by_mode[1].0, pct(st.by_mode[1]),
                    st.by_mode[2].0, pct(st.by_mode[2]));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Decision;
    use crate::ruleset::{Options, Profile};

    fn house_coinche() -> Ruleset {
        let options = Options { announcements: false, all_trump_no_trump: false, generale: false, ..Options::defaults(Profile::HouseCoinche) };
        Ruleset::for_evaluation(Profile::HouseCoinche, options).unwrap()
    }

    fn spec(toml: &str, name: &str) -> AgentSpec {
        let mut s = AgentSpec::from_toml_str(toml).unwrap();
        s.name = name.into();
        s
    }

    const RULE: &str = "profiles = \"house_coinche, upstream_legacy\"\n[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"rule\"\n";
    const MAXI: &str = "profiles = \"house_coinche, upstream_legacy\"\n[bid]\nstrategy = \"maxi\"\n[play]\nmethod = \"rule\"\n";

    fn scores(r: &PairedReport) -> Vec<[[i32; 2]; 2]> {
        r.deals.iter().map(|d| [d.tables[0].score, d.tables[1].score]).collect()
    }

    /// Même graine, mêmes résultats, quel que soit le nombre de fils ; autre graine,
    /// autres donnes.
    #[test]
    fn paired_runs_are_reproducible() {
        let (a, b) = (spec(MAXI, "maxi"), spec(RULE, "rule"));
        let config = |seed, threads| PairedConfig { ruleset: house_coinche(), deals: 40, seed, threads };
        let one = run_paired(&a, &b, &config(7, 1)).unwrap();
        let three = run_paired(&a, &b, &config(7, 3)).unwrap();
        assert_eq!(scores(&one), scores(&three));
        assert_eq!(one.a_advantage().0, three.a_advantage().0);
        let other = run_paired(&a, &b, &config(8, 3)).unwrap();
        assert_ne!(scores(&one), scores(&other));
        // Les deux tables d'une donne partent des mêmes mains.
        assert_eq!(paired_deal_state(&config(7, 1), 5).hands, paired_deal_state(&config(7, 3), 5).hands);
        assert!(one.a.faults.is_empty() && one.b.faults.is_empty());
        assert_eq!(one.deals.len(), 40);
    }

    /// TRU-06 : sous `house_coinche` avec TA/SA, les bots heuristiques annoncent TA et SA
    /// eux-mêmes, sans faute (enchère illégale, panique), et l'arène compte par mode.
    #[test]
    fn heuristic_bots_bid_all_trump_and_no_trump_in_the_arena() {
        let options = Options { announcements: false, generale: false, ..Options::defaults(Profile::HouseCoinche) };
        let ruleset = Ruleset::for_evaluation(Profile::HouseCoinche, options).unwrap();
        let (a, b) = (spec(MAXI, "maxi"), spec(RULE, "rule"));
        let report = run_paired(&a, &b, &PairedConfig { ruleset, deals: 150, seed: 6, threads: 2 }).unwrap();
        assert!(report.a.faults.is_empty() && report.b.faults.is_empty(), "{:?} {:?}", report.a.faults, report.b.faults);
        for st in [&report.a, &report.b] {
            let modes = st.by_mode;
            assert_eq!(modes.iter().map(|m| m.0).sum::<u32>(), st.contracts);
            assert!(modes[1].0 + modes[2].0 > 0, "{} : {modes:?}", st.name);
        }
        assert!(report.summary().contains("par mode"));
    }

    /// Un bot qui ne déclare pas le profil, ou qui charge un modèle, n'est pas assis.
    #[test]
    fn bots_without_the_profile_are_refused() {
        let legacy_only = spec("[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"rule\"\n", "legacy");
        let config = PairedConfig { ruleset: house_coinche(), deals: 1, seed: 1, threads: 1 };
        assert!(run_paired(&legacy_only, &spec(RULE, "rule"), &config).is_err());
        let legacy = PairedConfig { ruleset: Ruleset::UPSTREAM_LEGACY, ..config };
        assert!(run_paired(&legacy_only, &spec(RULE, "rule"), &legacy).is_ok());
    }

    /// Joueur espion : vérifie que chaque position reçue est déjà masquée (point fixe de
    /// `masked_view`), et joue la première action légale.
    struct Spy {
        seat: u8,
        seen: usize,
    }

    impl Player for Spy {
        fn label(&self) -> &str {
            "spy"
        }
        fn seat(&self) -> u8 {
            self.seat
        }
        fn init_deal(&mut self, state: &GameState) {
            assert_eq!(masked_view(state, self.seat, None), *state, "mains réelles reçues au début");
            self.seen += 1;
        }
        fn observe(&mut self, state: &GameState, player: u8, action: u8) {
            let forced = (state.phase == Phase::Playing && player != self.seat).then_some((player, action));
            assert_eq!(masked_view(state, self.seat, forced), *state, "mains réelles reçues en observation");
            self.seen += 1;
        }
        fn decide(&mut self, state: &GameState, _ctx: &MatchContext) -> Result<Decision, AgentError> {
            assert_eq!(masked_view(state, self.seat, None), *state, "mains réelles reçues à la décision");
            self.seen += 1;
            Ok(Decision::bare(state.legal_actions().trailing_zeros() as u8, "spy"))
        }
    }

    /// Aucune fuite : à chaque appel, le joueur ne reçoit que la position masquée pour son
    /// siège. La vraie répartition n'est jamais la répartition canonique sur ces donnes.
    #[test]
    fn players_only_ever_receive_masked_positions() {
        let config = PairedConfig { ruleset: house_coinche(), deals: 30, seed: 3, threads: 1 };
        let rule = spec(RULE, "rule");
        let mut seen = 0;
        for i in 0..config.deals {
            let mut state = paired_deal_state(&config, i);
            assert_ne!(masked_view(&state, 1, None), state, "donne {i} déjà canonique : test sans objet");
            let mut players: [Box<dyn Player>; 4] = [
                rule.build(0).unwrap(),
                Box::new(Spy { seat: 1, seen: 0 }),
                rule.build(2).unwrap(),
                rule.build(3).unwrap(),
            ];
            let mut ctx = MatchContext::new(state.dealer);
            let run = play_deal_hidden(&mut state, &mut players, &mut ctx);
            assert!(run.faults.is_empty(), "{:?}", run.faults);
            seen += run.decisions.len();
        }
        assert!(seen > 30 * 32);
    }

    /// Joueur fautif : illégal, puis erreur, puis panique, en boucle.
    struct Faulty {
        seat: u8,
        calls: u32,
    }

    impl Player for Faulty {
        fn label(&self) -> &str {
            "faulty"
        }
        fn seat(&self) -> u8 {
            self.seat
        }
        fn init_deal(&mut self, _state: &GameState) {}
        fn observe(&mut self, _state: &GameState, _player: u8, _action: u8) {}
        fn decide(&mut self, state: &GameState, _ctx: &MatchContext) -> Result<Decision, AgentError> {
            self.calls += 1;
            match self.calls % 3 {
                1 => Ok(Decision::bare((!state.legal_actions()).trailing_zeros() as u8, "faulty")),
                2 => Err(AgentError::Config("en panne".into())),
                _ => panic!("panique volontaire"),
            }
        }
    }

    /// Une action illégale n'est jamais acceptée : la faute est comptée, la première action
    /// légale est jouée à la place, et la donne va au bout.
    #[test]
    fn faults_are_counted_and_never_accepted() {
        let config = PairedConfig { ruleset: house_coinche(), deals: 1, seed: 11, threads: 1 };
        let rule = spec(RULE, "rule");
        let mut state = paired_deal_state(&config, 0);
        let mut players: [Box<dyn Player>; 4] = [
            rule.build(0).unwrap(),
            rule.build(1).unwrap(),
            Box::new(Faulty { seat: 2, calls: 0 }),
            rule.build(3).unwrap(),
        ];
        let mut ctx = MatchContext::new(state.dealer);
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let run = play_deal_hidden(&mut state, &mut players, &mut ctx);
        std::panic::set_hook(hook);
        assert!(state.is_terminal());
        let calls = run.decisions.iter().filter(|d| d.seat == 2).count();
        assert_eq!(run.faults.len(), calls, "chaque appel du joueur fautif est une faute");
        assert!(run.faults.iter().all(|f| f.seat() == 2));
        assert!(run.faults.iter().any(|f| matches!(f, Fault::Illegal { .. })));
        assert!(run.faults.iter().any(|f| matches!(f, Fault::Error { .. })));
        assert!(run.faults.iter().any(|f| matches!(f, Fault::Panic { .. })));
    }

    #[test]
    fn percentiles_use_the_nearest_rank() {
        let v: Vec<u64> = (1..=100).collect();
        assert_eq!(percentile(&v, 0.50), Some(50));
        assert_eq!(percentile(&v, 0.95), Some(95));
        assert_eq!(percentile(&v, 0.99), Some(99));
        assert_eq!(percentile(&[7], 0.99), Some(7));
        assert_eq!(percentile(&[], 0.5), None);
    }
}
