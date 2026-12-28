//! Harnais des fixtures de score (ticket RUL-02).
//!
//! Les fixtures S01–S25 sont lues **dans le règlement lui-même**
//! (`docs/rules/house-rules.md`, §8 et §9.1) et non recopiées ici : une fixture du
//! règlement ne se modifie jamais pour faire passer un test, et elle ne peut pas
//! diverger de sa copie s'il n'y a pas de copie.
//!
//! Notation (celle du §8) : `contrat ; P ; A ; B ; M ; résultat spécial` → `T/D`, où
//! P, A et B sont donnés « preneurs/défense ». Chaque fixture est jouée pour les quatre
//! sièges preneurs possibles, ce qui vérifie au passage la symétrie des camps.
//!
//! Chaque fixture maison appartient au ticket qui la rend verte (`OWNERS`) ; son test
//! reste `#[ignore]` jusque-là. Le barème `upstream_legacy` a sa propre table, dans la
//! même notation : ce sont les tests historiques de `engine/scoring.rs`, réexprimés.

use colver_core::ruleset::ScoringPolicy;
use colver_core::scoring::{
    score_deal, ContractKind, DealOutcome, Doubling, ScoreBreakdown, ScoredContract, Sweep,
};

const HOUSE_RULES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/rules/house-rules.md"));

// ── Lecture des fixtures ──

#[derive(Debug, Clone)]
struct Fixture {
    id: String,
    profile: String,
    contract: ContractKind,
    /// Points de plis preneurs/défense, dans la convention du §7 (dix de der à 10).
    trick_points: [i16; 2],
    announcements: [i16; 2],
    belote: [i16; 2],
    doubling: Doubling,
    special: Option<String>,
    expected: [i16; 2],
    /// Le score attendu précise « générale détectée ».
    expect_generale: bool,
    /// Le score attendu précise « contrat réussi ».
    expect_made: bool,
}

/// Qui a fait les huit plis, selon la mention du résultat spécial.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SweepBy {
    Nobody,
    TakerTeam,
    Defense,
    Declarer,
    Partner,
}

fn sweep_by(special: Option<&str>) -> SweepBy {
    match special {
        None | Some("litige") | Some("meilleure annonce à la défense") => SweepBy::Nobody,
        // Le camp preneur fait tous les plis, répartis entre ses deux joueurs.
        Some("équipe T 8 plis" | "capot spontané" | "capot non annoncé" | "un pli gagné par le partenaire") => {
            SweepBy::TakerTeam
        }
        Some("défense 8 plis") => SweepBy::Defense,
        Some("déclarant 8 plis") => SweepBy::Declarer,
        Some("partenaire T 8 plis") => SweepBy::Partner,
        Some(other) => panic!("résultat spécial inconnu du harnais : {other:?}"),
    }
}

fn pair(field: &str, id: &str) -> [i16; 2] {
    if field == "—" {
        return [0, 0];
    }
    let (t, d) = field
        .split_once('/')
        .unwrap_or_else(|| panic!("{id} : paire attendue, lu {field:?}"));
    let n = |s: &str| s.trim().parse::<i16>().unwrap_or_else(|_| panic!("{id} : nombre attendu, lu {s:?}"));
    [n(t), n(d)]
}

fn contract_kind(field: &str, id: &str) -> ContractKind {
    match field {
        "Générale" => ContractKind::Generale,
        "prise" => ContractKind::Take,
        _ => match field.strip_prefix("Capot ") {
            Some(v) => ContractKind::Capot(v.parse().unwrap_or_else(|_| panic!("{id} : capot {v:?}"))),
            None => ContractKind::Points(field.parse().unwrap_or_else(|_| panic!("{id} : contrat {field:?}"))),
        },
    }
}

fn doubling(field: &str, id: &str) -> Doubling {
    // Le multiplicateur s'écrit 1, 2, puis 4 en maison (M du §7) et 3 sous
    // upstream_legacy, dont le surcontré triple le contrat : c'est le même niveau.
    match field {
        "1" => Doubling::None,
        "2" => Doubling::Coinche,
        "3" | "4" => Doubling::Surcoinche,
        _ => panic!("{id} : multiplicateur {field:?}"),
    }
}

/// Lit les lignes `| Sxx | Profil | entrée | attendu |` d'un texte au format du §8.
fn parse_table(text: &str, prefix: char) -> Vec<Fixture> {
    let mut out = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() != 4 {
            continue;
        }
        let id = cells[0];
        if !(id.len() == 3 && id.starts_with(prefix) && id[1..].chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        let input: Vec<&str> = cells[2].split(';').map(str::trim).collect();
        assert!(input.len() == 5 || input.len() == 6, "{id} : 5 ou 6 champs attendus, lu {input:?}");
        let expected: Vec<&str> = cells[3].split(';').map(str::trim).collect();
        let notes = &expected[1..];
        for note in notes {
            assert!(
                matches!(*note, "générale détectée" | "contrat réussi"),
                "{id} : mention inconnue du harnais : {note:?}"
            );
        }
        let special = input.get(5).map(|s| s.to_string());
        let by = sweep_by(special.as_deref());
        let mut trick_points = pair(input[1], id);
        // S25 note les points de plis « augmentés » (§7.2 : 252 sur un capot, le dix de
        // der y valant 100). Le harnais les ramène à la convention du §7 — dix de der à
        // 10, somme 162 — et le capot passe par `Sweep`, qui porte la prime.
        if trick_points[0] + trick_points[1] == 252 {
            let team = match by {
                SweepBy::TakerTeam | SweepBy::Declarer | SweepBy::Partner => 0,
                SweepBy::Defense => 1,
                SweepBy::Nobody => panic!("{id} : 252 points de plis sans capot"),
            };
            trick_points[team] -= 90;
        }
        assert_eq!(trick_points[0] + trick_points[1], 162, "{id} : P doit faire 162");
        match by {
            SweepBy::Nobody => {}
            SweepBy::Defense => assert_eq!(trick_points[1], 162, "{id} : capot défense sans tous les points"),
            _ => assert_eq!(trick_points[0], 162, "{id} : capot preneur sans tous les points"),
        }
        out.push(Fixture {
            id: id.to_string(),
            profile: cells[1].to_string(),
            contract: contract_kind(input[0], id),
            trick_points,
            announcements: pair(input[2], id),
            belote: pair(input[3], id),
            doubling: doubling(input[4], id),
            special,
            expected: pair(expected[0], id),
            expect_generale: notes.contains(&"générale détectée"),
            expect_made: notes.contains(&"contrat réussi"),
        });
    }
    out
}

fn house_fixtures() -> Vec<Fixture> {
    parse_table(HOUSE_RULES, 'S')
}

fn policy_of(profile: &str) -> ScoringPolicy {
    match profile {
        "Coinche" => ScoringPolicy::Coinche,
        "Contrée" => ScoringPolicy::Contree,
        "Classique" => ScoringPolicy::Classic,
        "Legacy" => ScoringPolicy::Legacy,
        other => panic!("profil inconnu du harnais : {other:?}"),
    }
}

// ── Exécution ──

/// La fixture, jouée avec le preneur au siège `declarer`.
fn outcome(f: &Fixture, declarer: u8) -> DealOutcome {
    let taker = (declarer % 2) as usize;
    let partner = (declarer + 2) % 4;
    let by_team = |pts: [i16; 2]| {
        let mut out = [0; 2];
        out[taker] = pts[0];
        out[1 - taker] = pts[1];
        out
    };
    let sweep = match sweep_by(f.special.as_deref()) {
        SweepBy::Nobody => Sweep::None,
        SweepBy::TakerTeam => Sweep::Team(taker as u8),
        SweepBy::Defense => Sweep::Team(1 - taker as u8),
        SweepBy::Declarer => Sweep::Player(declarer),
        SweepBy::Partner => Sweep::Player(partner),
    };
    DealOutcome {
        contract: ScoredContract {
            kind: f.contract,
            team: taker as u8,
            declarer,
            doubling: f.doubling,
        },
        trick_points: by_team(f.trick_points),
        sweep,
        belote: by_team(f.belote),
        announcements: by_team(f.announcements),
    }
}

/// Écarts entre le barème et la fixture, pour les quatre sièges preneurs.
fn check(policy: ScoringPolicy, f: &Fixture) -> Vec<String> {
    let mut errors = Vec::new();
    for declarer in 0..4u8 {
        let taker = (declarer % 2) as usize;
        let outcome = outcome(f, declarer);
        let s: ScoreBreakdown = match score_deal(policy, &outcome) {
            Ok(s) => s,
            Err(e) => {
                errors.push(format!("{} (preneur {declarer}) : {e}", f.id));
                continue;
            }
        };
        let got = [s.credited[taker], s.credited[1 - taker]];
        if got != f.expected {
            errors.push(format!(
                "{} (preneur {declarer}) : attendu {}/{}, obtenu {}/{}",
                f.id, f.expected[0], f.expected[1], got[0], got[1]
            ));
        }
        if f.expect_made && !s.made {
            errors.push(format!("{} (preneur {declarer}) : contrat réussi attendu", f.id));
        }
        if f.expect_generale && !matches!(s.sweep, Sweep::Player(_)) {
            errors.push(format!("{} (preneur {declarer}) : générale détectée attendue", f.id));
        }
    }
    errors
}

/// Ticket qui rend chaque fixture maison verte (`docs/tickets.md`, critères d'acceptation).
const OWNERS: [(&str, &[&str]); 5] = [
    (
        "SCO-01",
        &["S01", "S02", "S05", "S06", "S08", "S09", "S10", "S11", "S12", "S13", "S16", "S17", "S20"],
    ),
    ("ANN-04", &["S03", "S04", "S07", "S21"]),
    ("GEN-02", &["S18", "S19"]),
    ("CON-01", &["S14", "S22", "S23", "S24", "S25"]),
    ("CLA-02", &["S15"]),
];

fn check_owned(ticket: &str) {
    let ids = OWNERS.iter().find(|(t, _)| *t == ticket).unwrap().1;
    let fixtures = house_fixtures();
    let mut errors = Vec::new();
    for id in ids {
        let f = fixtures.iter().find(|f| f.id == *id).unwrap();
        errors.extend(check(policy_of(&f.profile), f));
    }
    assert!(errors.is_empty(), "{ticket} :\n{}", errors.join("\n"));
}

#[test]
fn every_house_fixture_is_read_and_owned_by_one_ticket() {
    let fixtures = house_fixtures();
    let ids: Vec<&str> = fixtures.iter().map(|f| f.id.as_str()).collect();
    let expected: Vec<String> = (1..=25).map(|i| format!("S{i:02}")).collect();
    assert_eq!(ids, expected, "le harnais doit lire S01–S25, dans l'ordre, une fois chacune");

    for f in &fixtures {
        let owners: Vec<&str> = OWNERS.iter().filter(|(_, ids)| ids.contains(&f.id.as_str())).map(|(t, _)| *t).collect();
        assert_eq!(owners.len(), 1, "{} doit appartenir à un seul ticket, vu {owners:?}", f.id);
        let profile = match owners[0] {
            "CON-01" => "Contrée",
            "CLA-02" => "Classique",
            _ => "Coinche",
        };
        assert_eq!(f.profile, profile, "{} : profil", f.id);
        policy_of(&f.profile);
    }

    // Quelques lectures épinglées, pour que le harnais ne se trompe pas en silence.
    let get = |id: &str| fixtures.iter().find(|f| f.id == id).unwrap().clone();
    let s10 = get("S10");
    assert_eq!(s10.contract, ContractKind::Capot(250));
    assert_eq!(outcome(&s10, 0).sweep, Sweep::Team(0));
    let s13 = get("S13");
    assert!(s13.expect_generale);
    assert_eq!(outcome(&s13, 1).sweep, Sweep::Player(3), "partenaire du preneur Est = Ouest");
    let s15 = get("S15");
    assert_eq!(s15.contract, ContractKind::Take);
    assert!(s15.expect_made);
    let s19 = get("S19");
    assert_eq!(s19.contract, ContractKind::Generale);
    assert_eq!(outcome(&s19, 2).sweep, Sweep::Team(0), "un pli au partenaire : capot d'équipe, pas générale");
    let s06 = get("S06");
    assert_eq!(s06.doubling, Doubling::Surcoinche);
    assert_eq!(outcome(&s06, 1).belote, [20, 0], "belote défense, preneur Est-Ouest");
    let s21 = get("S21");
    assert_eq!(s21.announcements, [0, 50]);
    let s25 = get("S25");
    assert_eq!(s25.trick_points, [162, 0], "252 augmentés ramenés à 162 + capot");
    assert_eq!(outcome(&s25, 0).sweep, Sweep::Team(0));
}

#[test]
fn house_fixtures_sco_01() {
    check_owned("SCO-01");
}

#[test]
#[ignore = "ANN-04 : score avec annonces"]
fn house_fixtures_ann_04() {
    check_owned("ANN-04");
}

#[test]
fn house_fixtures_gen_02() {
    check_owned("GEN-02");
}

#[test]
#[ignore = "CON-01 : profil house_contree"]
fn house_fixtures_con_01() {
    check_owned("CON-01");
}

#[test]
#[ignore = "CLA-02 : score classique"]
fn house_fixtures_cla_02() {
    check_owned("CLA-02");
}

// ── upstream_legacy ──

/// Les tests historiques de `engine/scoring.rs`, réexprimés dans la notation du §8,
/// plus les capots non annoncés et le capot de la défense. Points de plis à 162 : le
/// barème legacy compte lui-même 252 sur un capot réalisé.
const LEGACY_TABLE: &str = "
| L01 | Legacy | 80 ; 87/75 ; 0/0 ; 0/0 ; 1 | 167/75 |
| L02 | Legacy | 80 ; 92/70 ; 0/0 ; 0/0 ; 1 | 172/70 |
| L03 | Legacy | 100 ; 82/80 ; 0/0 ; 0/0 ; 1 | 0/262 |
| L04 | Legacy | 80 ; 100/62 ; 0/0 ; 0/0 ; 2 | 322/0 |
| L05 | Legacy | 100 ; 90/72 ; 0/0 ; 0/0 ; 2 | 0/362 |
| L06 | Legacy | 80 ; 100/62 ; 0/0 ; 0/0 ; 3 | 402/0 |
| L07 | Legacy | Capot 250 ; 162/0 ; 0/0 ; 0/0 ; 1 ; équipe T 8 plis | 502/0 |
| L08 | Legacy | Capot 250 ; 140/22 ; 0/0 ; 0/0 ; 1 | 0/412 |
| L09 | Legacy | Capot 250 ; 140/22 ; 0/0 ; 0/0 ; 2 | 0/662 |
| L10 | Legacy | Capot 250 ; 140/22 ; 0/0 ; 0/0 ; 3 | 0/912 |
| L11 | Legacy | Capot 250 ; 140/22 ; 0/0 ; 20/0 ; 1 | 0/432 |
| L12 | Legacy | Capot 250 ; 162/0 ; 0/0 ; 0/20 ; 1 ; équipe T 8 plis | 502/20 |
| L13 | Legacy | Capot 250 ; 162/0 ; 0/0 ; 0/0 ; 2 ; équipe T 8 plis | 752/0 |
| L14 | Legacy | Capot 250 ; 162/0 ; 0/0 ; 0/0 ; 3 ; équipe T 8 plis | 1002/0 |
| L15 | Legacy | 80 ; 92/70 ; 0/0 ; 20/0 ; 1 | 192/70 |
| L16 | Legacy | 100 ; 88/74 ; 0/0 ; 20/0 ; 1 | 208/74 |
| L17 | Legacy | 130 ; 82/80 ; 0/0 ; 0/20 ; 1 | 0/312 |
| L18 | Legacy | 160 ; 20/142 ; 0/0 ; 20/20 ; 3 | 0/682 |
| L19 | Legacy | 100 ; 162/0 ; 0/0 ; 0/0 ; 1 ; capot spontané | 352/0 |
| L20 | Legacy | 100 ; 162/0 ; 0/0 ; 0/0 ; 2 ; capot spontané | 452/0 |
| L21 | Legacy | 100 ; 0/162 ; 0/0 ; 0/0 ; 1 ; défense 8 plis | 0/262 |
| L22 | Legacy | 100 ; 162/0 ; 0/0 ; 0/0 ; 1 ; partenaire T 8 plis | 352/0 |
";

#[test]
fn legacy_table_is_scored_by_the_legacy_policy() {
    let fixtures = parse_table(LEGACY_TABLE, 'L');
    assert_eq!(fixtures.len(), 22);
    let errors: Vec<String> = fixtures.iter().flat_map(|f| check(ScoringPolicy::Legacy, f)).collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

/// Les fixtures maison S01–S17 sous le barème historique, annonces retirées : la
/// colonne « Colver » du tableau de `docs/analyse-ecarts-regles-maison.md` §2.6.
/// C'est l'écart que les tickets SCO-01, ANN-04 et CON-01 doivent combler.
#[test]
fn legacy_policy_reproduces_the_gap_analysis() {
    let colver: [(&str, [i16; 2]); 16] = [
        ("S01", [212, 50]),
        ("S02", [0, 262]),
        ("S03", [0, 282]),
        ("S04", [160, 82]),
        ("S05", [382, 0]),
        ("S06", [482, 0]),
        ("S07", [0, 402]),
        ("S08", [220, 72]),
        ("S09", [0, 262]),
        ("S10", [502, 0]),
        ("S11", [352, 0]),
        ("S12", [0, 262]),
        ("S13", [352, 0]),
        ("S14", [212, 50]),
        ("S16", [0, 282]),
        ("S17", [362, 0]),
    ];
    let fixtures = house_fixtures();
    let mut errors = Vec::new();
    for (id, expected) in colver {
        let mut f = fixtures.iter().find(|f| f.id == id).unwrap().clone();
        f.announcements = [0, 0];
        f.expected = expected;
        f.expect_generale = false;
        errors.extend(check(ScoringPolicy::Legacy, &f));
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn legacy_policy_refuses_what_upstream_legacy_does_not_have() {
    let base = parse_table(LEGACY_TABLE, 'L').remove(1);
    let refused = |f: Fixture| score_deal(ScoringPolicy::Legacy, &outcome(&f, 0)).is_err();
    assert!(!refused(base.clone()));
    assert!(refused(Fixture { announcements: [20, 0], ..base.clone() }), "annonces");
    assert!(refused(Fixture { contract: ContractKind::Generale, ..base.clone() }), "générale");
    assert!(refused(Fixture { contract: ContractKind::Take, ..base.clone() }), "prise classique");
    assert!(refused(Fixture { contract: ContractKind::Capot(260), ..base }), "capot à 260");
}

#[test]
fn house_policies_are_not_implemented_yet() {
    let f = house_fixtures().remove(0);
    for policy in [ScoringPolicy::Contree, ScoringPolicy::Classic] {
        let err = score_deal(policy, &outcome(&f, 0)).unwrap_err();
        assert!(err.to_string().contains("not implemented"), "{policy:?} : {err}");
    }
}

/// La coinche de tes règles refuse ce qui n'est pas à elle : la générale coinchée,
/// qui n'existe pas (ARB-10), le capot à 260 (contrée) et la prise classique.
#[test]
fn coinche_policy_refuses_what_belongs_to_other_tickets() {
    let base = house_fixtures().remove(0); // S01
    let refused = |f: Fixture| score_deal(ScoringPolicy::Coinche, &outcome(&f, 0)).is_err();
    assert!(!refused(base.clone()));
    let generale = Fixture { contract: ContractKind::Generale, doubling: Doubling::None, ..base.clone() };
    assert!(!refused(generale.clone()), "générale (GEN-02)");
    assert!(refused(Fixture { doubling: Doubling::Coinche, ..generale.clone() }), "générale coinchée");
    assert!(refused(Fixture { doubling: Doubling::Surcoinche, ..generale }), "générale surcoinchée");
    assert!(refused(Fixture { contract: ContractKind::Capot(260), ..base.clone() }), "capot 260");
    assert!(refused(Fixture { contract: ContractKind::Take, ..base }), "prise classique");
}

// ── Propriétés sur des donnes jouées ──

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Donnes jouées au hasard sous upstream_legacy : la donne terminale se lit comme un
/// `DealOutcome` cohérent (162 points de plis, capot vu par les plis) et le
/// `ScoreBreakdown` crédite exactement ce que marque `deal_score`.
#[test]
fn played_deals_read_as_consistent_outcomes() {
    use colver_core::scoring::deal_breakdown;
    use colver_core::state::GameState;

    let mut sweeps = 0;
    let mut scored = 0;
    for i in 0..3000u64 {
        let mut rng = SplitMix64(0x5C0E_0000_0000_0000 ^ i);
        let mut cards: [u8; 32] = core::array::from_fn(|c| c as u8);
        for k in (1..32).rev() {
            cards.swap(k, (rng.next() % (k as u64 + 1)) as usize);
        }
        let mut hands = [0u32; 4];
        for (k, &c) in cards.iter().enumerate() {
            hands[k / 8] |= 1 << c;
        }
        let mut state = GameState::new((i % 4) as u8, hands);
        while !state.is_terminal() {
            let mask = state.legal_actions();
            assert_ne!(mask, 0);
            // Enchères : passer une fois sur deux, pour obtenir des contrats variés.
            let pool = if state.legal_actions() & !1 != 0 && rng.next() % 2 == 0 { mask & !1 } else { mask };
            let mut m = pool;
            for _ in 0..rng.next() % pool.count_ones() as u64 {
                m &= m - 1;
            }
            state.step(m.trailing_zeros() as u8);
        }
        if state.contract.value == 0 {
            continue; // donne annulée : rien à marquer
        }
        let outcome = DealOutcome::from_state(&state);
        assert_eq!(outcome.trick_points[0] + outcome.trick_points[1], 162, "donne {i}");
        let team_sweep = (0..2).find(|&t| state.tricks_won[t] == 8).map(|t| t as u8);
        assert_eq!(outcome.sweep.team(), team_sweep, "donne {i}");
        sweeps += usize::from(team_sweep.is_some());
        let breakdown = deal_breakdown(&state).unwrap();
        assert_eq!(breakdown.credited, state.deal_score().scores, "donne {i}");
        assert!(breakdown.credited.iter().all(|&s| s >= 0), "donne {i}");
        scored += 1;
    }
    assert!(scored > 1000 && sweeps > 0, "{scored} donnes marquées, {sweeps} capots");
}

/// SCO-01 : donnes jouées au hasard sous `house_coinche` (atout couleur, sans
/// annonces) : aucun score négatif, et le critère de réussite est celui du §7.1.
#[test]
fn house_coinche_deals_never_score_negative() {
    use colver_core::ruleset::RulesetId;
    use colver_core::scoring::deal_breakdown;
    use colver_core::state::GameState;

    // house_coinche sans option : 1 × 8 (voir `RulesetId`).
    let house = RulesetId::from_raw(8);
    assert_eq!(house.rules().unwrap().scoring, ScoringPolicy::Coinche);
    let (mut scored, mut made, mut doubled) = (0, 0, 0);
    for i in 0..3000u64 {
        let mut rng = SplitMix64(0xC014_C4E0_0000_0000 ^ i);
        let mut cards: [u8; 32] = core::array::from_fn(|c| c as u8);
        for k in (1..32).rev() {
            cards.swap(k, (rng.next() % (k as u64 + 1)) as usize);
        }
        let mut hands = [0u32; 4];
        for (k, &c) in cards.iter().enumerate() {
            hands[k / 8] |= 1 << c;
        }
        let mut state = GameState::new((i % 4) as u8, hands);
        state.ruleset = house;
        while !state.is_terminal() {
            let mask = state.legal_actions();
            let pool = if mask & !1 != 0 && rng.next() % 2 == 0 { mask & !1 } else { mask };
            let mut m = pool;
            for _ in 0..rng.next() % pool.count_ones() as u64 {
                m &= m - 1;
            }
            state.step(m.trailing_zeros() as u8);
        }
        if state.contract.value == 0 {
            continue;
        }
        let b = deal_breakdown(&state).unwrap();
        assert!(b.credited.iter().all(|&s| s >= 0), "donne {i} : {b:?}");
        let taker = state.contract.team as usize;
        let p_t = b.trick_points[taker];
        let expect_made = if state.contract.value == 25 {
            b.sweep.team() == Some(taker as u8)
        } else {
            p_t >= 82 && p_t + b.belote[taker] >= b.contract_value
        };
        assert_eq!(b.made, expect_made, "donne {i} : {b:?}");
        assert_eq!(b.credited, state.deal_score().scores, "donne {i}");
        scored += 1;
        made += usize::from(b.made);
        doubled += usize::from(b.multiplier > 1);
    }
    // Les enchères aléatoires montent haut et contrent presque toujours : peu de
    // réussites, mais assez pour exercer la branche.
    assert!(scored > 1000 && made > 20 && doubled > 100, "{scored} donnes, {made} réussies, {doubled} contrées");
}

/// GEN-02 : générales jouées sous `house_coinche` (générale seule, sans annonces).
/// Une donne sur deux, le déclarant a les huit atouts et réussit forcément. Barème
/// d'ARB-07 : réussie T = 162 + 500 + B_T, D = B_D (aucun pli à la défense) ;
/// chutée T = B_T, D = 162 + 500 + B_D ; multiplicateur 1, aucune prime.
#[test]
fn house_coinche_generales_score_per_arb_07() {
    use colver_core::bid_schema::apply_bid;
    use colver_core::ruleset::RulesetId;
    use colver_core::scoring::deal_breakdown;
    use colver_core::state::{GameState, Phase};

    let house = RulesetId::from_raw(12); // house_coinche, générale seule
    let (mut scored, mut made) = (0, 0);
    for i in 0..2000u64 {
        let mut rng = SplitMix64(0x6E02_0000_0000_0000 ^ i);
        let dealer = (i % 4) as u8;
        let declarer = (dealer + 1 + (rng.next() % 4) as u8) % 4;
        let trump = (rng.next() % 4) as u8;
        let mut cards: [u8; 32] = core::array::from_fn(|c| c as u8);
        for k in (1..32).rev() {
            cards.swap(k, (rng.next() % (k as u64 + 1)) as usize);
        }
        if i % 2 == 0 {
            // Les huit atouts en tête du paquet, donnés au déclarant.
            cards.sort_by_key(|&c| u8::from(c / 8 != trump));
            cards.rotate_right(8 * declarer as usize);
        }
        let mut hands = [0u32; 4];
        for (k, &c) in cards.iter().enumerate() {
            hands[k / 8] |= 1 << c;
        }
        let mut state = GameState::new(dealer, hands);
        state.ruleset = house;
        while state.current_player != declarer {
            apply_bid(&mut state, 0).unwrap();
        }
        apply_bid(&mut state, 63 + trump).unwrap();
        assert_eq!(state.phase, Phase::Playing);
        while !state.is_terminal() {
            let mask = state.legal_actions();
            let mut m = mask;
            for _ in 0..rng.next() % mask.count_ones() as u64 {
                m &= m - 1;
            }
            state.step(m.trailing_zeros() as u8);
        }
        let b = deal_breakdown(&state).unwrap_or_else(|e| panic!("donne {i} : {e}"));
        let taker = (declarer % 2) as usize;
        let alone = state.tricks_by_player()[declarer as usize] == 8;
        assert_eq!(b.made, alone, "donne {i} : {b:?}");
        assert_eq!((b.contract_value, b.multiplier, b.capot_bonus), (500, 1, [0, 0]), "donne {i}");
        let mut expected = [0i16; 2];
        if alone {
            expected[taker] = 662 + b.belote[taker];
            expected[1 - taker] = b.belote[1 - taker];
        } else {
            expected[taker] = b.belote[taker];
            expected[1 - taker] = 662 + b.belote[1 - taker];
        }
        assert_eq!(b.credited, expected, "donne {i} : {b:?}");
        assert_eq!(b.credited, state.deal_score().scores, "donne {i}");
        if i % 2 == 0 {
            assert!(b.made, "donne {i} : huit atouts, générale réussie");
        }
        scored += 1;
        made += usize::from(b.made);
    }
    assert!(scored == 2000 && made >= 1000 && made < 2000, "{made} réussies sur {scored}");
}
