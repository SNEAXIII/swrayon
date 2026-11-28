use swrayon::derived::{DamageSkill, Derived, DerivedCriteria};
use swrayon::export::Monster;
use swrayon::skills::Skills;
use swrayon::stats::{self, Sheet};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

fn monster(artifact_hp: f64) -> Monster {
    Monster {
        unit_id: 1,
        master_id: 14105,
        level: 40,
        stars: 6,
        element: 3,
        base: [10000.0, 900.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        artifact: [artifact_hp, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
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
    let m = monster(1000.0);
    let sheet = stats::sheet_stats(&m, &[], None);
    let mut c = DerivedCriteria::default();
    let [dmg, ehp, ehp_d] = c.values(&m, &sheet, 100.0);
    // Sans skill : DMG = 0.
    close(dmg, 0.0);
    // PV 10 000 + 1 000 = 11 000, DEF 500 : 11 000 × (1140 + 1750) / 1000 = 31 790.
    close(ehp, 31_790.0);
    // DEF × 0,3 = 150 : 11 000 × (1140 + 525) / 1000 = 18 315.
    close(ehp_d, 18_315.0);

    // Tours + guilde, +25 % de base : ignorés par défaut (fiche, comme SWOP).
    c.combat_pct = [25.0, 25.0, 25.0];
    close(c.values(&m, &sheet, 100.0)[1], 31_790.0);
    // `ehp_combat` : PV 11 000 + 2 500 = 13 500, DEF 500 + 125 = 625.
    c.ehp_combat = true;
    let [_, ehp, ehp_d] = c.values(&m, &sheet, 100.0);
    // 13 500 × (1140 + 2187,5) / 1000 = 44 921,25.
    close(ehp, 44_921.25);
    // DEF 187,5 : 13 500 × (1140 + 656,25) / 1000 = 24 249,375.
    close(ehp_d, 24_249.375);
}

#[test]
fn luna_s3_against_gb12_boss() {
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let m = monster(0.0);
    let skill = DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap();
    // Niveau 4 : deux montées « Damage +10 % », la troisième est un cooldown. 0 coup → 1.
    close(skill.bonus, 0.2);
    assert_eq!(skill.hits, 1);

    let c = DerivedCriteria {
        combat_pct: [25.0, 25.0, 25.0],
        cd_points: 25.0,
        skill: Some(skill),
        target_hp: 238_620.0,
        target_def: 2208.0,
        target_spd: 90.0,
        ..DerivedCriteria::default()
    };
    let mut sheet = m.base;
    sheet[Sheet::Atk] = 2500.0;
    sheet[Sheet::Cd] = 150.0;
    // ATK de combat 2 500 + 900 × 25 % = 2 725.
    // Formule : 7,2 × 2 725 + 0,15 × 238 620 = 19 620 + 35 793 = 55 413.
    // × 1,2 (montées) × 1 coup × (1 + (150 + 25) / 100) = 2,75 → 182 862,9.
    // × 1000 / (1140 + 3,5 × 2 208) = 1000 / 8 868 → 20 620,53…
    let expected = 55_413.0 * 1.2 * 2.75 * 1000.0 / 8868.0;
    close(c.values(&m, &sheet, 120.0)[Derived::Dmg as usize], expected);
    close(expected, 20_620.534_506_089_3);
}

#[test]
fn one_hp_roll_is_one_ehp_roll() {
    // Sans artefact ni tours : sans runes, PV = base, donc +8 % de base = +8 % d'EHP.
    let m = monster(0.0);
    let mut c = DerivedCriteria {
        weights: [0.0, 1.0, 0.0],
        ..DerivedCriteria::default()
    };
    c.set_without(&m, 15.0);
    close(c.without[Derived::Ehp as usize], 28_900.0);

    let mut sheet = stats::sheet_stats(&m, &[], None);
    sheet[Sheet::Hp] += 800.0;
    close(c.score(&c.values(&m, &sheet, 115.0)), 1.0);
    let mut hp_weight = [0.0; 8];
    hp_weight[Sheet::Hp] = 1.0;
    close(stats::score(&m, &sheet, &hp_weight), 1.0);
}

#[test]
fn dmg_without_skill_is_ignored() {
    let m = monster(0.0);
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
