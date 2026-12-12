use swrayon::assign::Assignment;
use swrayon::bestiary::{Bestiary, Entry};
use swrayon::config::Team;
use swrayon::derived::Derived;
use swrayon::export::{Account, Effect, Monster, Rune, Stat, Sub};
use swrayon::report;
use swrayon::search::{Build, BuildCriteria, SearchOutcome};
use swrayon::stats;
use swrayon::turns;

fn monster(unit_id: u64, master_id: u32) -> Monster {
    Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element: 2,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        skills: Vec::new(),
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
        ancient: false,
        locked: false,
        rarity: 5,
    }
}

fn bestiary() -> Bestiary {
    let entry = |id, name: &str| Entry {
        com2us_id: id,
        name: name.into(),
        element: "Fire".into(),
        lead: None,
        image_filename: String::new(),
        archetype: String::new(),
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
            build: Build {
                runes: [0; 6],
                artifacts: [None; 2],
                relic: None,
            },
            score: 0.0,
        },
        criteria: BuildCriteria::default(),
        runes,
        artifacts: Vec::new(),
        relic: None,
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
        ..Default::default()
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

    let origins: Vec<String> = r.monsters[0]
        .runes
        .iter()
        .map(|r| r.origin.text())
        .collect();
    assert_eq!(origins, ["taken from Bravo", "taken from Charlie", "free"]);
    assert_eq!(r.donors.len(), 1);
    assert_eq!(
        (r.donors[0].name.as_str(), r.donors[0].runes),
        ("Charlie", 1)
    );

    let text = report::render(&r);
    assert!(text.contains("removal cost 85 000"), "{text}");
    assert!(text.contains("Donors: Charlie (1 rune)"), "{text}");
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
        Some("grind SPD +3")
    );
}

#[test]
fn impossible_line() {
    assert_eq!(
        report::impossible_text(&[("SPD", 287.0, 279.4)]),
        "SPD ≥ 287 requested, 279 max"
    );
    // Demandé fractionnaire (lead) : arrondi au-dessus, sans bruit de flottant.
    assert_eq!(
        report::impossible_text(&[("SPD", 317.37, 300.2)]),
        "SPD ≥ 318 requested, 300 max"
    );
    assert_eq!(
        report::impossible_text(&[("SPD", 287.000000001, 279.0)]),
        "SPD ≥ 287 requested, 279 max"
    );
    assert_eq!(
        report::impossible_text(&[("CR", 85.0, 92.0), ("SPD", 287.0, 291.0)]),
        "minimums incompatible together: CR ≥ 85 (max 92), SPD ≥ 287 (max 291)"
    );

    let account = Account {
        monsters: vec![monster(1, 1)],
        runes: vec![],
        ..Default::default()
    };
    let mut a = found(1, "Alpha", vec![]);
    a.outcome = SearchOutcome::Impossible {
        blocking: vec![("SPD", 287.0, 279.0)],
    };
    let text = report::render(&report::build(&account, &bestiary(), &[], &[a]));
    assert!(
        text.contains("Impossible: SPD ≥ 287 requested, 279 max"),
        "{text}"
    );
}

/// Alpha passe d'une rune SPD 10 en place à une rune libre SPD 20 ; Bravo garde la sienne.
#[test]
fn before_after_comparison() {
    let account = Account {
        monsters: vec![monster(1, 1), monster(2, 2)],
        runes: vec![
            rune(11, 1, 6, vec![sub(Stat::Spd, 10.0)], Some(1)),
            rune(21, 1, 6, vec![], Some(2)),
            rune(40, 1, 6, vec![sub(Stat::Spd, 20.0)], None),
        ],
        ..Default::default()
    };
    let team = Team {
        name: "e".into(),
        members: vec![1, 2],
        enemies: vec![115],
        boosts: vec![],
    };
    let mut alpha = found(1, "Alpha", vec![40]);
    alpha.criteria.weights = stats::stats_from_names([("SPD", 1.0)]).unwrap();
    let after = [alpha, found(2, "Bravo", vec![21])];
    // Les runes en place ; les critères sont repris du build (poids SPD d'Alpha).
    let before = [found(1, "Alpha", vec![11]), found(2, "Bravo", vec![21])];
    let r = report::build_compared(
        &account,
        &bestiary(),
        std::slice::from_ref(&team),
        &before,
        &after,
    );

    let a = &r.monsters[0];
    let b = a.before.as_ref().expect("Alpha's state before");
    assert_eq!((b.combat_speed, a.combat_speed), (110.0, 120.0));
    assert_eq!(
        (b.ticks, a.ticks),
        (stats::ticks(110.0), stats::ticks(120.0))
    );
    assert_eq!(b.stats[1], a.stats[1], "ATK unchanged");
    assert!(
        b.score > 0.0 && a.score > b.score,
        "{} → {}",
        b.score,
        a.score
    );
    assert_eq!(
        r.monsters[1].before.as_ref().map(|b| b.stats),
        Some(r.monsters[1].stats)
    );

    let speeds = |alpha: u32| [("Alpha".to_string(), alpha), ("Bravo".to_string(), 100)];
    assert_eq!(
        r.teams[0].before,
        Some(turns::simulate(&team, &speeds(110)))
    );
    assert_eq!(r.teams[0].order, turns::simulate(&team, &speeds(120)));

    let text = report::render(&r);
    for line in [
        "== Alpha — score ",
        "SPD 110 → 120 (+10)",
        "ATK 1304 → 1304 (+0)",
        "Combat speed 110 → 120 (",
        "== Bravo — unchanged, score 0.0",
        "Turn order before (tick): ",
        "Turn order after (tick): ",
        "Total score gain: +",
    ] {
        assert!(text.contains(line), "{line} missing from:\n{text}");
    }
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["monsters"][0]["before"]["combat_speed"], 110.0);
    assert!(json["teams"][0]["before"]["turns"].is_array());

    // `build` seul (`actuel`) n'a pas d'état avant.
    let plain = report::build(&account, &bestiary(), &[], &after);
    assert!(plain.monsters[0].before.is_none());
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json["monsters"][0].get("before").is_none());
}

#[test]
fn derived_lines_before_and_after() {
    let account = Account {
        monsters: vec![monster(1, 1)],
        runes: vec![
            rune(11, 1, 6, vec![sub(Stat::Spd, 10.0)], Some(1)),
            rune(40, 1, 6, vec![sub(Stat::HpPct, 16.0)], None),
        ],
        ..Default::default()
    };
    let mut alpha = found(1, "Alpha", vec![40]);
    alpha.criteria.derived.weights[Derived::Ehp as usize] = 1.0;
    alpha
        .criteria
        .derived
        .set_without(&account.monsters[0], 0.0);
    let r = report::build_compared(
        &account,
        &bestiary(),
        &[],
        &[found(1, "Alpha", vec![11])],
        &[alpha],
    );
    // EHP = PV × (1142 + 3,572 × 500) / 1000 = PV × 2,928 : 10 000 → 29 280, 11 600 → 33 964,8.
    let text = report::render(&r);
    assert!(
        text.contains("   EHP 29280 → 33965 (+4685)\n"),
        "missing from:\n{text}"
    );
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["monsters"][0]["derived"][0]["name"], "EHP");
    assert_eq!(json["monsters"][0]["before"]["derived"][0], 29280.0);
}

#[test]
fn capped_accuracy_line() {
    let line = |acc: f64| {
        let account = Account {
            monsters: vec![monster(1, 1)],
            runes: vec![rune(40, 1, 6, vec![sub(Stat::Acc, acc)], None)],
            ..Default::default()
        };
        let mut alpha = found(1, "Alpha", vec![40]);
        alpha.criteria.derived.boss_res = Some(69.0);
        let r = report::build(&account, &bestiary(), &[], &[alpha]);
        r.monsters[0].accuracy_text().unwrap()
    };
    assert_eq!(
        line(60.0),
        "Accuracy: dungeon max RES 69 %, capped at 54 %, ACC 60 %: capped"
    );
    assert_eq!(
        line(48.0),
        "Accuracy: dungeon max RES 69 %, capped at 54 %, ACC 48 %: 6 % short"
    );
}

#[test]
fn no_derived_criteria_leaves_the_report_unchanged() {
    let account = Account {
        monsters: vec![monster(1, 1)],
        runes: vec![rune(40, 1, 6, vec![], None)],
        ..Default::default()
    };
    let r = report::build(&account, &bestiary(), &[], &[found(1, "Alpha", vec![40])]);
    let text = report::render(&r);
    assert!(
        !text.contains("EHP") && !text.contains("Accuracy"),
        "{text}"
    );
    let json = serde_json::to_value(&r).unwrap();
    assert!(json["monsters"][0].get("derived").is_none());
    assert!(json["monsters"][0].get("accuracy").is_none());
}
