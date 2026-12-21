//! Corpus de caractérisation du profil `upstream_legacy` (ticket T-004).
//!
//! Ce test rejoue un corpus déterministe de donnes et compare chaque résultat à
//! `tests/fixtures/legacy_corpus.txt`. Il fige le comportement **actuel** du moteur
//! — légalité des coups, enchères, plis, belote, barème, solveur double-dummy — pour
//! que toute modification de règle sous un profil maison puisse prouver qu'elle ne
//! change rien à `upstream_legacy`.
//!
//! Trois parties :
//! - `R` : donnes jouées avec des coups légaux tirés au hasard (graine fixe). Couvre
//!   largement les enchères (coinche, surcoinche, capot, donne annulée) et la légalité,
//!   via une empreinte de tous les masques d'actions légales rencontrés.
//! - `H` : donnes jouées par des bots heuristiques déterministes. Couvre des contrats
//!   réalistes, réussis comme chutés, donc le barème.
//! - `D` : solveur double-dummy sur des donnes fixes, pour chacun des quatre atouts.
//!
//! Le hasard vient d'un splitmix64 local et non de `rand`, pour que le corpus ne
//! dépende ni de l'algorithme ni de la version de cette crate.
//!
//! Régénérer (seulement si le changement de comportement est voulu et justifié) :
//!
//! ```text
//! COLVER_REGEN_LEGACY_CORPUS=1 cargo test -p colver-core --test legacy_corpus
//! ```

use colver_core::agent::{AgentSpec, MatchContext, Player};
use colver_core::card::CardSet;
use colver_core::solver::solve_for_trump;
use colver_core::state::{GameState, Phase};
use std::fmt::Write as _;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/legacy_corpus.txt");
const FORMAT_VERSION: u32 = 1;

const RANDOM_DEALS: u64 = 1000;
const HEURISTIC_DEALS: u64 = 300;
const DD_DEALS: u64 = 12;

// ── Hasard déterministe ──

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Donne de 8 cartes par siège, mélange de Fisher-Yates sur 32 cartes.
fn deal(rng: &mut SplitMix64) -> [CardSet; 4] {
    let mut cards: [u8; 32] = core::array::from_fn(|i| i as u8);
    for i in (1..32).rev() {
        let j = rng.below(i as u64 + 1) as usize;
        cards.swap(i, j);
    }
    let mut hands = [0u32; 4];
    for (i, &c) in cards.iter().enumerate() {
        hands[i / 8] |= 1u32 << c;
    }
    hands
}

// ── Empreinte des masques légaux ──

struct Fnv64(u64);

impl Fnv64 {
    fn new() -> Self {
        Fnv64(0xCBF2_9CE4_8422_2325)
    }

    fn feed(&mut self, value: u64) {
        for b in value.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}

// ── Mise en forme d'une donne ──

fn hex_hands(h: &[CardSet; 4]) -> String {
    format!("{:08x}.{:08x}.{:08x}.{:08x}", h[0], h[1], h[2], h[3])
}

fn summary(state: &GameState) -> String {
    let c = &state.contract;
    let score = state.deal_score().scores;
    format!(
        "c:{},{},{},{} p:{},{} t:{},{} b:{},{} s:{},{}",
        c.trump, c.value, c.team, c.coinche,
        state.points[0], state.points[1],
        state.tricks_won[0], state.tricks_won[1],
        state.belote[0], state.belote[1],
        score[0], score[1],
    )
}

fn actions_hex(actions: &[u8]) -> String {
    actions.iter().map(|a| format!("{a:02x}")).collect()
}

// ── Partie R : coups légaux aléatoires ──

/// Choisit une action légale. Pendant les enchères, « passe » est tirée une fois
/// sur deux quand elle est légale : sans ce biais, presque chaque donne monterait
/// au capot dès le premier tour.
fn random_action(state: &GameState, rng: &mut SplitMix64) -> u8 {
    let mask = state.legal_actions();
    assert!(mask != 0, "masque vide hors fin de donne");
    if state.phase == Phase::Bidding && mask & 1 != 0 && rng.below(2) == 0 {
        return 0;
    }
    let candidates = if state.phase == Phase::Bidding && mask & !1 != 0 { mask & !1 } else { mask };
    let k = rng.below(candidates.count_ones() as u64) as u32;
    let mut m = candidates;
    for _ in 0..k {
        m &= m - 1;
    }
    m.trailing_zeros() as u8
}

fn random_part(out: &mut String) {
    for i in 0..RANDOM_DEALS {
        let mut rng = SplitMix64(0x5EED_0000_0000_0000 ^ i);
        let hands = deal(&mut rng);
        let dealer = (i % 4) as u8;
        let mut state = GameState::new(dealer, hands);
        let mut actions = Vec::with_capacity(40);
        let mut masks = Fnv64::new();
        while !state.is_terminal() {
            masks.feed(state.legal_actions());
            let a = random_action(&state, &mut rng);
            actions.push(a);
            state.step(a);
        }
        writeln!(
            out,
            "R {i} d:{dealer} h:{} a:{} m:{:016x} {}",
            hex_hands(&hands), actions_hex(&actions), masks.0, summary(&state)
        )
        .unwrap();
    }
}

// ── Partie H : bots heuristiques ──

const NS_SPEC: &str = "[bid]\nstrategy = \"heuristic\"\n[play]\nmethod = \"heuristic\"\n";
const EW_SPEC: &str = "[bid]\nstrategy = \"improved_v2\"\n[play]\nmethod = \"rule\"\n";

fn heuristic_part(out: &mut String) {
    let ns = AgentSpec::from_toml_str(NS_SPEC).expect("spec N-S");
    let ew = AgentSpec::from_toml_str(EW_SPEC).expect("spec E-O");
    let mut players: [Box<dyn Player>; 4] = [
        ns.build(0).unwrap(),
        ew.build(1).unwrap(),
        ns.build(2).unwrap(),
        ew.build(3).unwrap(),
    ];
    for i in 0..HEURISTIC_DEALS {
        let mut rng = SplitMix64(0x4E55_0000_0000_0000 ^ i);
        let hands = deal(&mut rng);
        let dealer = (i % 4) as u8;
        let mut state = GameState::new(dealer, hands);
        let mut ctx = MatchContext::new(dealer);
        ctx.reset_deal(dealer);
        for p in players.iter_mut() {
            p.init_deal(&state);
        }
        let mut actions = Vec::with_capacity(40);
        while !state.is_terminal() {
            let seat = state.current_player();
            let before = state;
            let a = players[seat as usize].action(&before, &ctx).expect("décision");
            assert!(before.legal_actions() & (1u64 << a) != 0, "action illégale d'un bot");
            for p in players.iter_mut() {
                p.observe(&before, seat, a);
            }
            ctx.track(&before, a);
            actions.push(a);
            state.step(a);
        }
        writeln!(
            out,
            "H {i} d:{dealer} h:{} a:{} {}",
            hex_hands(&hands), actions_hex(&actions), summary(&state)
        )
        .unwrap();
    }
}

// ── Partie D : solveur double-dummy ──

fn dd_part(out: &mut String) {
    for i in 0..DD_DEALS {
        let mut rng = SplitMix64(0xDD00_0000_0000_0000 ^ i);
        let hands = deal(&mut rng);
        let dealer = (i % 4) as u8;
        let mut line = format!("D {i} d:{dealer} h:{}", hex_hands(&hands));
        for trump in 0..4u8 {
            let [ns, ew] = solve_for_trump(hands, dealer, trump);
            write!(line, " {trump}:{ns},{ew}").unwrap();
        }
        writeln!(out, "{line}").unwrap();
    }
}

// ── Le corpus ──

fn build_corpus() -> String {
    let mut out = String::new();
    writeln!(out, "# Corpus de caractérisation upstream_legacy — format {FORMAT_VERSION}").unwrap();
    writeln!(out, "# Généré par colver-core/tests/legacy_corpus.rs ; ne pas éditer à la main.").unwrap();
    writeln!(out, "# R/H : <id> d:<donneur> h:<mains N.E.S.O en hexa> a:<actions> [m:<empreinte des masques légaux>]").unwrap();
    writeln!(out, "#       c:<atout>,<valeur/10>,<camp preneur>,<coinche> p:<points> t:<plis> b:<belote> s:<score de donne>").unwrap();
    writeln!(out, "# D   : <id> d:<donneur> h:<mains> <atout>:<points N-S>,<points E-O> pour chaque atout").unwrap();
    random_part(&mut out);
    heuristic_part(&mut out);
    dd_part(&mut out);
    out
}

#[test]
fn legacy_corpus_is_unchanged() {
    let corpus = build_corpus();

    if std::env::var_os("COLVER_REGEN_LEGACY_CORPUS").is_some() {
        std::fs::write(FIXTURE, &corpus).expect("écriture du corpus");
        eprintln!("corpus régénéré : {FIXTURE}");
        return;
    }

    let expected = std::fs::read_to_string(FIXTURE).unwrap_or_else(|e| {
        panic!("corpus introuvable ({FIXTURE}) : {e}\nLe générer avec COLVER_REGEN_LEGACY_CORPUS=1")
    });

    let mut mismatches = 0usize;
    let mut first = None;
    for (n, (got, want)) in corpus.lines().zip(expected.lines()).enumerate() {
        if got != want {
            mismatches += 1;
            first.get_or_insert((n + 1, got.to_string(), want.to_string()));
        }
    }
    let (got_len, want_len) = (corpus.lines().count(), expected.lines().count());

    if let Some((line, got, want)) = first {
        panic!(
            "upstream_legacy a changé : {mismatches} ligne(s) différente(s).\n\
             Première, ligne {line} :\n  attendu : {want}\n  obtenu  : {got}\n\
             Si le changement est voulu et justifié, régénérer avec COLVER_REGEN_LEGACY_CORPUS=1."
        );
    }
    assert_eq!(got_len, want_len, "nombre de lignes du corpus différent");
}
