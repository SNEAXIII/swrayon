use swrayon::assign::Assignment;
use swrayon::bestiary::{Bestiary, Entry};
use swrayon::export::{Account, Effect, Monster, Rune, Stat, Sub};
use swrayon::report;
use swrayon::search::{Criteria, SearchOutcome};
use swrayon::stats;

fn monster(unit_id: u64, master_id: u32) -> Monster {
    Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element: 2,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        artifact: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    }
}

fn sub(stat: Stat, value: f64) -> Sub {
    Sub {
        stat,
        value,
        gem: false,
        grind: 0.0,
    }
}

fn rune(id: u64, slot: u8, stars: u8, subs: Vec<Sub>, owner: Option<u64>) -> Rune {
    Rune {
        id,
        slot,
        set_id: 13,
        stars,
        upgrade: 15,
        main: Effect {
            stat: Stat::AtkPct,
            value: 63.0,
        },
        innate: None,
        subs,
        owner,
    }
}

fn bestiary() -> Bestiary {
    let entry = |id, name: &str| Entry {
        com2us_id: id,
        name: name.into(),
        element: "Fire".into(),
        lead: None,
    };
    Bestiary(vec![
        entry(1, "Alpha"),
        entry(2, "Bravo"),
        entry(3, "Charlie"),
    ])
}

fn found(unit_id: u64, name: &str, runes: Vec<u64>) -> Assignment {
    Assignment {
        unit_id,
        name: name.into(),
        outcome: SearchOutcome::Found {
            runes: [0; 6],
            score: 0.0,
        },
        criteria: Criteria::default(),
        runes,
        trace: Default::default(),
    }
}

/// Alpha et Bravo dans le groupe, Charlie donneur. Alpha prend la rune 6★ de Bravo et la 4★ de
/// Charlie ; Bravo prend la 6★ d'Alpha ; la 5★ d'Alpha retourne à l'inventaire.
#[test]
fn removal_cost_with_donor_and_internal_swap() {
    let account = Account {
        monsters: vec![monster(1, 1), monster(2, 2), monster(3, 3)],
        runes: vec![
            rune(11, 1, 6, vec![], Some(1)),
            rune(12, 2, 5, vec![], Some(1)),
            rune(21, 1, 6, vec![], Some(2)),
            rune(32, 2, 4, vec![], Some(3)),
            rune(40, 3, 6, vec![], None),
        ],
    };
    let assignments = [
        found(1, "Alpha", vec![21, 32, 40]),
        found(2, "Bravo", vec![11]),
    ];
    let r = report::build(&account, &bestiary(), &[], &assignments);

    // Alpha perd 11 (50 000) et 12 (25 000), prend 32 à Charlie (10 000) ; 21 compte chez Bravo.
    assert_eq!(r.monsters[0].removal_cost, 85_000);
    // Bravo perd 21 (50 000) ; 11 compte déjà chez Alpha.
    assert_eq!(r.monsters[1].removal_cost, 50_000);
    assert_eq!(r.removal_cost, 135_000);

    let origins: Vec<&str> = r.monsters[0]
        .runes
        .iter()
        .map(|r| r.origin.as_str())
        .collect();
    assert_eq!(origins, ["pris sur Bravo", "pris sur Charlie", "libre"]);
    assert_eq!(r.donors.len(), 1);
    assert_eq!(
        (r.donors[0].name.as_str(), r.donors[0].runes),
        ("Charlie", 1)
    );

    let text = report::render(&r);
    assert!(text.contains("coût de retrait 85 000"), "{text}");
    assert!(text.contains("Donneurs : Charlie (1 rune)"), "{text}");
}

#[test]
fn gem_replaces_unweighted_sub() {
    let m = monster(1, 1);
    let weights = stats::stats_from_names([("CR", 1.0), ("ACC", 1.0)]).unwrap();
    let r = rune(1, 2, 6, vec![sub(Stat::Res, 8.0), sub(Stat::Cr, 6.0)], None);
    // RES sans poids → ACC 11 gagne 11/8 roll ; remplacer CR ne gagnerait que 11/8 − 1.
    assert_eq!(
        report::gem_suggestion(&m, &r, &weights).as_deref(),
        Some("gemme RES 8 → ACC 11")
    );
    // Rien ne gagne sans poids.
    assert_eq!(report::gem_suggestion(&m, &r, &[0.0; 8]), None);

    // Une rune déjà gemmée ne regemme que sa sub gemmée, et une sub CR ne se remplace pas.
    let mut gemmed = r.clone();
    gemmed.subs[1].gem = true;
    assert_eq!(report::gem_suggestion(&m, &gemmed, &weights), None);
    gemmed.subs[1].gem = false;
    gemmed.subs[0].gem = true;
    assert_eq!(
        report::gem_suggestion(&m, &gemmed, &weights).as_deref(),
        Some("gemme RES 8 → ACC 11")
    );
}

#[test]
fn gem_never_replaces_a_spd_sub() {
    let m = monster(1, 1);
    // SPD sans poids : remplacer SPD 4 par CD 10 gagnerait, mais SPD ne se remplace jamais,
    // gemmée ou non. Seule la sub DEF fixe peut céder sa place.
    let weights = stats::stats_from_names([("CD", 1.0)]).unwrap();
    let mut r = rune(1, 2, 6, vec![sub(Stat::Spd, 4.0)], None);
    assert_eq!(report::gem_suggestion(&m, &r, &weights), None);
    r.subs[0].gem = true;
    assert_eq!(report::gem_suggestion(&m, &r, &weights), None);
    r.subs.push(sub(Stat::Def, 10.0));
    r.subs[0].gem = false;
    assert_eq!(
        report::gem_suggestion(&m, &r, &weights).as_deref(),
        Some("gemme DEF 10 → CD 10")
    );
}

#[test]
fn grind_uses_remaining_margin() {
    let m = monster(1, 1);
    let weights = stats::stats_from_names([("SPD", 1.0), ("CR", 3.0)]).unwrap();
    let mut spd = sub(Stat::Spd, 9.0);
    spd.grind = 2.0;
    let r = rune(1, 2, 6, vec![spd, sub(Stat::Cr, 6.0)], None);
    assert_eq!(
        report::grind_suggestion(&m, &r, &weights).as_deref(),
        Some("meule SPD +3")
    );
}

#[test]
fn impossible_line() {
    assert_eq!(
        report::impossible_text(&[("SPD", 287.0, 279.4)]),
        "SPD ≥ 287 demandé, 279 max"
    );
    // Demandé fractionnaire (lead) : arrondi au-dessus, sans bruit de flottant.
    assert_eq!(
        report::impossible_text(&[("SPD", 317.37, 300.2)]),
        "SPD ≥ 318 demandé, 300 max"
    );
    assert_eq!(
        report::impossible_text(&[("SPD", 287.000000001, 279.0)]),
        "SPD ≥ 287 demandé, 279 max"
    );
    assert_eq!(
        report::impossible_text(&[("CR", 85.0, 92.0), ("SPD", 287.0, 291.0)]),
        "minimums incompatibles ensemble : CR ≥ 85 (max 92), SPD ≥ 287 (max 291)"
    );

    let account = Account {
        monsters: vec![monster(1, 1)],
        runes: vec![],
    };
    let mut a = found(1, "Alpha", vec![]);
    a.outcome = SearchOutcome::Impossible {
        blocking: vec![("SPD", 287.0, 279.0)],
    };
    let text = report::render(&report::build(&account, &bestiary(), &[], &[a]));
    assert!(
        text.contains("Impossible : SPD ≥ 287 demandé, 279 max"),
        "{text}"
    );
}
