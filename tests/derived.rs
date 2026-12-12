use swrayon::derived::{DamageSkill, Derived, DerivedCriteria};
use swrayon::export::Monster;
use swrayon::skills::Skills;
use swrayon::stats::{self, Sheet};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

fn monster() -> Monster {
    Monster {
        unit_id: 1,
        master_id: 14105,
        level: 40,
        stars: 6,
        element: 3,
        base: [10000.0, 900.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        skills: vec![(5505, 2), (5510, 3), (5515, 4)],
    }
}

#[test]
fn names() {
    for d in Derived::ALL {
        assert_eq!(Derived::from_name(d.name()), Some(d));
    }
    assert_eq!(Derived::EhpD.name(), "EHP_D");
    assert_eq!(Derived::from_name("ehp"), None);
}

#[test]
fn ehp_and_broken_def() {
    let m = monster();
    let sheet = stats::sheet_stats(&m, &[], None);
    let mut c = DerivedCriteria::default();
    let [dmg, ehp, ehp_d] = c.values(&m, &sheet, 100.0);
    // Sans skill : DMG = 0.
    close(dmg, 0.0);
    // PV 10 000, DEF 500 : 10 000 × (1142 + 3,572 × 500) / 1000 = 29 280.
    close(ehp, 29_280.0);
    // DEF × 0,3 = 150 : 10 000 × (1142 + 3,572 × 150) / 1000 = 16 778.
    close(ehp_d, 16_778.0);

    // Tours + guilde, +25 % de base : ignorés par défaut (fiche, comme SWOP).
    c.combat_pct = [25.0, 25.0, 25.0];
    close(c.values(&m, &sheet, 100.0)[1], 29_280.0);
    // `ehp_combat` : PV 10 000 + 2 500 = 12 500, DEF 500 + 125 = 625.
    c.ehp_combat = true;
    let [_, ehp, ehp_d] = c.values(&m, &sheet, 100.0);
    // 12 500 × (1142 + 3,572 × 625) / 1000 = 12 500 × 3,3745 = 42 181,25.
    close(ehp, 42_181.25);
    // DEF 187,5 : 12 500 × (1142 + 3,572 × 187,5) / 1000 = 12 500 × 1,81175 = 22 646,875.
    close(ehp_d, 22_646.875);
}

#[test]
fn luna_s3_against_gb12_boss() {
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let m = monster();
    let skill = DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap();
    // Niveau 4 : deux montées « Damage +10 % », la troisième est un cooldown. 0 coup → 1.
    close(skill.bonus, 0.2);
    assert_eq!(skill.hits, 1);
    // Compté au niveau max même non monté ; le niveau actuel n'est qu'affiché.
    let raw = Monster {
        skills: vec![(5515, 1)],
        ..monster()
    };
    let low = DamageSkill::new(skills.get(5515).unwrap(), &raw).unwrap();
    close(low.bonus, 0.2);
    assert!(low.name.ends_with(" lv 1/4"), "{}", low.name);

    let c = DerivedCriteria {
        combat_pct: [25.0, 25.0, 25.0],
        cd_points: 25.0,
        skill: Some(skill),
        target_hp: 238_620.0,
        target_def: 2208.0,
        target_spd: 90.0,
        assume_crit: true,
        ..DerivedCriteria::default()
    };
    let mut sheet = m.base;
    sheet[Sheet::Atk] = 2500.0;
    sheet[Sheet::Cd] = 150.0;
    // ATK de combat 2 500 + 900 × 25 % = 2 725.
    // Formule : 7,2 × 2 725 + 0,15 × 238 620 = 19 620 + 35 793 = 55 413.
    // × 1 coup × (1 + 0,2 (montées) + 1,75 (CD 150 + 25)) = 2,95 (montées additives).
    // × 1000 / (1142 + 3,572 × 2 208) = 1000 / 9 028,976.
    let expected = 55_413.0 * 2.95 * 1000.0 / 9_028.976;
    close(c.values(&m, &sheet, 120.0)[Derived::Dmg as usize], expected);
    close(expected, 18_104.860_396_129_08);
}

#[test]
fn one_hp_roll_is_one_ehp_roll() {
    // Sans artefact ni tours : sans runes, PV = base, donc +8 % de base = +8 % d'EHP.
    let m = monster();
    let mut c = DerivedCriteria {
        weights: [0.0, 1.0, 0.0],
        ..DerivedCriteria::default()
    };
    c.set_without(&m, 15.0);
    close(c.without[Derived::Ehp as usize], 29_280.0);

    let mut sheet = stats::sheet_stats(&m, &[], None);
    sheet[Sheet::Hp] += 800.0;
    close(c.score(&c.values(&m, &sheet, 115.0)), 1.0);
    let mut hp_weight = [0.0; 8];
    hp_weight[Sheet::Hp] = 1.0;
    close(stats::score(&m, &sheet, &hp_weight), 1.0);
}

#[test]
fn dmg_without_skill_is_ignored() {
    let m = monster();
    let mut c = DerivedCriteria {
        min: [Some(1e9), None, None],
        weights: [5.0, 0.0, 0.0],
        ..DerivedCriteria::default()
    };
    c.set_without(&m, 0.0);
    assert!(c.is_empty());
    close(c.score(&c.values(&m, &m.base, 100.0)), 0.0);
    c.weights[Derived::EhpD as usize] = 1.0;
    assert!(!c.is_empty());
}

#[test]
fn average_crit_unless_assumed() {
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let m = monster();
    let mut c = DerivedCriteria {
        skill: Some(DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap()),
        ..DerivedCriteria::default()
    };
    let mut sheet = m.base;
    sheet[Sheet::Cr] = 50.0;
    sheet[Sheet::Cd] = 100.0;
    let avg = c.values(&m, &sheet, 100.0)[0];
    c.assume_crit = true;
    let crit = c.values(&m, &sheet, 100.0)[0];
    // Montées 0,2 (additives) : × (1 + 0,2 + 0,5 × 1) contre × (1 + 0,2 + 1).
    close(avg / crit, 1.7 / 2.2);
    // CR plafonné à 100 % : la moyenne rejoint le crit.
    sheet[Sheet::Cr] = 150.0;
    c.assume_crit = false;
    close(c.values(&m, &sheet, 100.0)[0], crit);
}
