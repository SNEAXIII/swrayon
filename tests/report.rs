use swrayon::assign::{self, Assignment};
use swrayon::bestiary::{Bestiary, Entry};
use swrayon::config::Team;
use swrayon::derived::{DamageSkill, DamageUse, Derived, Foe};
use swrayon::export::{Account, Effect, Monster, Rune, Stat, Sub};
use swrayon::gear::{Artifact, DmgMods, Relic, RelicFamily, RelicStat};
use swrayon::report::{self, Origin};
use swrayon::search::{self, Build, BuildCriteria, DmgLinear, SearchOutcome};
use swrayon::skills::Skills;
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
        team: None,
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
        proposals: Vec::new(),
        kill: None,
        stopped: false,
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
    let r = report::build(&account, &bestiary(), &[], &[a]);
    // Sans build : le titre le dit au lieu d'un score, et le monstre est listé.
    assert_eq!(r.monsters[0].title(), "Alpha — NO BUILD");
    assert_eq!(r.missing_builds(None).count(), 1);
    assert_eq!(r.missing_builds(Some("other team")).count(), 0);
    let text = report::render(&r);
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
        preset: true,
        opens: 0,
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
    let line_with = |acc: f64, passive: f64| {
        let account = Account {
            monsters: vec![monster(1, 1)],
            runes: vec![rune(40, 1, 6, vec![sub(Stat::Acc, acc)], None)],
            ..Default::default()
        };
        let mut alpha = found(1, "Alpha", vec![40]);
        alpha.criteria.derived.boss_res = Some(69.0);
        alpha.criteria.derived.acc_passive = passive;
        let r = report::build(&account, &bestiary(), &[], &[alpha]);
        r.monsters[0].accuracy_text().unwrap()
    };
    let line = |acc: f64| line_with(acc, 0.0);
    assert_eq!(
        line(60.0),
        "Accuracy: dungeon max RES 69 %, capped at 54 %, ACC 60 %: capped"
    );
    assert_eq!(
        line(48.0),
        "Accuracy: dungeon max RES 69 %, capped at 54 %, ACC 48 %: 6 % short"
    );
    // La précision d'un passif (Shaina) s'ajoute à la fiche (monstre de base ACC 0).
    assert_eq!(
        line_with(30.0, 25.0),
        "Accuracy: dungeon max RES 69 %, capped at 54 %, ACC 55 % (30 % + 25 % passive): capped"
    );
}

/// Les stats totales en combat : fiche plus tours, guilde, lead (CR, CD) et passifs (ACC).
#[test]
fn combat_totals_add_towers_lead_and_passives() {
    let account = Account {
        monsters: vec![monster(1, 1)],
        runes: vec![rune(40, 1, 6, vec![sub(Stat::Spd, 20.0)], None)],
        ..Default::default()
    };
    let mut alpha = found(1, "Alpha", vec![40]);
    let d = &mut alpha.criteria.derived;
    d.combat_pct = [25.0, 30.0, 25.0];
    d.cd_points = 25.0;
    d.lead_cr = 10.0;
    d.acc_passive = 25.0;
    let r = report::build(&account, &bestiary(), &[], &[alpha]);
    let m = &r.monsters[0];
    // ATK de fiche 800 + 63 % = 1304, plus 30 % de la base.
    assert_eq!(m.stats[1].1, 1304.0);
    assert_eq!(
        m.combat.map(|(_, v)| v),
        [12500.0, 1544.0, 625.0, 120.0, 25.0, 75.0, 15.0, 25.0]
    );
    let text = report::render(&r);
    let line =
        "In combat: HP 12500 · ATK 1544 · DEF 625 · SPD 120 · CR 25 · CD 75 · RES 15 · ACC 25";
    assert!(text.contains(line), "{line} missing from:\n{text}");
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

fn artifact(id: u64, rank: u8, owner: Option<u64>) -> Artifact {
    Artifact {
        id,
        slot: 1,
        element: 2,
        archetype: 0,
        intangible: false,
        rank,
        natural_rank: rank,
        level: 15,
        main: Some((Stat::Atk, 100.0)),
        effects: vec![(402, 6.0)],
        owner,
    }
}

/// Alpha prend l'artefact 7 (rang 5) à Charlie, hors du groupe, et perd le sien (8, rang 2) ;
/// il porte la relique 9, déjà gravée pour lui.
#[test]
fn artifact_taken_from_a_donor_and_relic() {
    let account = Account {
        monsters: vec![monster(1, 1), monster(3, 3)],
        runes: vec![rune(40, 1, 6, vec![], None)],
        artifacts: vec![artifact(7, 5, Some(3)), artifact(8, 2, Some(1))],
        relics: vec![Relic {
            id: 9,
            family: RelicFamily::Valiant,
            stat: RelicStat::Spd,
            upgrade: 10,
            main: Some((Stat::AtkPct, 20.0)),
            threshold: 10.0,
            bonus: 2.0,
            engraved: vec![1],
        }],
        ..Default::default()
    };
    let mut alpha = found(1, "Alpha", vec![40]);
    alpha.artifacts = vec![7];
    alpha.relic = Some(9);
    let worn = assign::loadout(&account, &alpha);
    alpha.criteria = search::with_loadout(&account.monsters[0], &worn, &alpha.criteria);
    let r = report::build(&account, &bestiary(), &[], &[alpha]);

    let m = &r.monsters[0];
    let [a] = &m.artifacts[..] else {
        panic!("{:?}", m.artifacts);
    };
    assert_eq!(
        a.origin,
        Origin::TakenFrom {
            unit_id: 3,
            name: "Charlie".into()
        }
    );
    assert_eq!(a.removal_cost, 30_000);
    // Sans `DMG` dans ses critères, l'effet CD S3 ne compte pas.
    assert!(a.effects.is_empty(), "{:?}", a.effects);
    // 2 000 pour l'artefact 8 qu'il perd, 30 000 pour le 7.
    assert_eq!(m.removal_cost, 32_000);
    assert_eq!(r.removal_cost, 32_000);
    assert_eq!(r.donors_text(), "Charlie (1 artifact)");
    // Fiche : ATK 800 + 504 (rune ATK% 63) + 100 (artefact) + 160 (main de relique, 20 % de la
    // base). Propriété, hors fiche : SPD 100, 10 tranches de 10 → ATK +20 %.
    assert_eq!(m.stats[1].1, 1564.0);
    let relic = m.relic.as_ref().expect("relic");
    assert_eq!(
        (relic.name.as_str(), relic.bonus.as_str(), relic.engraved),
        ("Valiant (SPD)", "ATK +20%", true)
    );

    let text = report::render(&r);
    for line in [
        "   Artifact 1 (Fire, Legend) ATK 100 · taken from Charlie (removal 30 000)\n",
        "   Relic Valiant (SPD) +10: ATK% 20 · bonus ATK +20% · engraved\n",
        "Donors: Charlie (1 artifact)\n",
        "Total removal cost: 32 000\n",
    ] {
        assert!(text.contains(line), "{line} missing from:\n{text}");
    }
    let json = serde_json::to_value(&r).unwrap();
    let a = &json["monsters"][0]["artifacts"][0];
    assert_eq!(a["origin"]["taken_from"]["name"], "Charlie");
    assert_eq!(a["removal_cost"], 30_000);
    assert_eq!(json["monsters"][0]["relic"]["engraved"], true);
    assert_eq!(json["donors"][0]["artifacts"], 1);
}

/// Un effet d'artefact compte dès qu'il a un poids écrit, ou qu'il change `DMG` quand `DMG`
/// compte : poids converti (`gear.dmg`) ou minimum. Ici CD S3 sur un `DMG` de S3 (Luna).
#[test]
fn useful_artifact_effects_follow_the_score() {
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let mut m = monster(1, 1);
    m.skills = vec![(5515, 4)];
    let skill = DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap();
    assert_eq!(skill.slot, 3);
    let account = Account {
        monsters: vec![m],
        runes: vec![rune(40, 1, 6, vec![], None)],
        artifacts: vec![artifact(7, 5, None)],
        ..Default::default()
    };
    let mut alpha = found(1, "Alpha", vec![40]);
    alpha.artifacts = vec![7];
    alpha.criteria.derived.assume_crit = true;
    alpha.criteria.derived.uses = vec![DamageUse {
        skill,
        casts: 1,
        foes: vec![Foe::unknown()],
    }];
    let effects = |set: &dyn Fn(&mut BuildCriteria)| {
        let mut a = alpha.clone();
        set(&mut a.criteria);
        let worn = assign::loadout(&account, &a);
        a.criteria = search::with_loadout(&account.monsters[0], &worn, &a.criteria);
        report::build(&account, &bestiary(), &[], &[a]).monsters[0].artifacts[0]
            .effects
            .clone()
    };
    // `DMG` a un skill mais ne compte pas.
    assert!(effects(&|_| {}).is_empty());
    assert_eq!(effects(&|c| c.gear.named = vec![(402, 0.5)]), ["CD S3 +6%"]);
    assert_eq!(
        effects(&|c| c.derived.min[Derived::Dmg as usize] = Some(1.0)),
        ["CD S3 +6%"]
    );
    let linear = |c: &mut BuildCriteria| {
        c.gear.dmg = Some(DmgLinear {
            sheet: account.monsters[0].base,
            speed: 100.0,
            mods: DmgMods::default(),
            without: [DmgMods::default(); 2],
            relic: None,
            scale: 1.0,
        })
    };
    assert_eq!(effects(&linear), ["CD S3 +6%"]);
}

/// Alpha est dans l'équipe en preset « p » (index 1) et hors équipe (physique) : ses runes
/// viennent de Charlie, hors du groupe. Les deux builds montrent la provenance et le coût de
/// retrait ; le total et les donneurs comptent une fois les pièces partagées. Alpha paraît deux
/// fois.
#[test]
fn preset_team_shows_origin_and_cost_counted_once() {
    let account = Account {
        monsters: vec![monster(1, 1), monster(3, 3)],
        runes: vec![
            rune(11, 1, 6, vec![], Some(1)),
            rune(32, 2, 4, vec![], Some(3)),
        ],
        artifacts: vec![artifact(7, 5, Some(3))],
        ..Default::default()
    };
    let team = |name: &str, preset| Team {
        name: name.into(),
        members: vec![1],
        preset,
        opens: 0,
        enemies: vec![],
        boosts: vec![],
    };
    let teams = [team("x", false), team("p", true)];
    let mut physical = found(1, "Alpha", vec![32]);
    physical.artifacts = vec![7];
    let mut preset = found(1, "Alpha", vec![32]);
    preset.artifacts = vec![7];
    preset.team = Some(1);

    let only = report::build(&account, &bestiary(), &teams, &[physical.clone()]);
    assert_eq!(only.monsters[0].removal_cost, 50_000 + 10_000 + 30_000);
    assert_eq!(only.donors.len(), 1);

    let r = report::build(&account, &bestiary(), &teams, &[physical, preset]);
    let (phys, pre) = (&r.monsters[0], &r.monsters[1]);
    assert_eq!(phys.team, None);
    assert_eq!(pre.team.as_deref(), Some("p"));
    assert_eq!(phys.removal_cost, 90_000);
    assert_eq!(pre.removal_cost, 90_000);
    assert!(matches!(
        pre.runes[0].origin,
        Origin::TakenFrom { unit_id: 3, .. }
    ));
    assert!(matches!(
        pre.artifacts[0].origin,
        Origin::TakenFrom { unit_id: 3, .. }
    ));
    assert_eq!(pre.artifacts[0].removal_cost, 30_000);
    // Les mêmes pièces dans les deux builds : un donneur, une rune et un artefact, payés une fois.
    assert_eq!(r.donors.len(), 1);
    assert_eq!((r.donors[0].runes, r.donors[0].artifacts), (1, 1));
    assert_eq!(r.removal_cost, 90_000);
    assert!(pre.title().starts_with("Alpha [p] —"), "{}", pre.title());
    let text = report::render(&r);
    assert!(text.contains("taken from"), "{text}");
}

#[test]
fn skills_below_max_are_noted_on_the_card_and_in_the_text() {
    let mut luna = monster(1, 1);
    luna.skills = vec![(5515, 3)];
    let account = Account {
        monsters: vec![luna],
        ..Default::default()
    };
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let mut r = report::build(&account, &bestiary(), &[], &[found(1, "Alpha", vec![])]);
    assert!(r.monsters[0].skills_not_max.is_empty());
    report::note_skills_not_max(&mut r, &account, &skills);
    assert_eq!(r.monsters[0].skills_not_max, ["S3 3/4"]);
    assert!(report::render(&r).contains("simulated at max): S3 3/4"));
    assert!(
        serde_json::to_string(&r)
            .unwrap()
            .contains("skills_not_max")
    );
}
