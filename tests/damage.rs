use swrayon::damage::{Crit, HitInput, def_factor, element_cr, hit};
use swrayon::derived::{DamageSkill, DamageUse, DerivedCriteria, Foe};
use swrayon::export::Monster;
use swrayon::skills::Skills;
use swrayon::stats::Sheet;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

fn input(crit: Crit) -> HitInput {
    HitInput {
        formula: 10_000.0,
        skillups: 0.2,
        hits: 2,
        crit,
        crit_dmg: 1.5,
        dmg_pct: 0.0,
        target_def: 800.0,
        variance: 1.0,
        additional: 0.0,
    }
}

#[test]
fn def_factor_is_the_swcalc_one() {
    // 1000 / (1142 + 3,572 × 800) = 1000 / 3 999,6.
    close(def_factor(800.0), 1000.0 / 3_999.6);
    close(def_factor(0.0), 1000.0 / 1142.0);
}

#[test]
fn critical_hit_adds_crit_damage_and_skillups() {
    // 10 000 × 2 coups × (1 + 0,2 + 1,5) × 1000 / 3 999,6.
    close(
        hit(&input(Crit::Always)),
        20_000.0 * 2.7 * def_factor(800.0),
    );
}

#[test]
fn non_critical_hit_keeps_the_skillups() {
    close(hit(&input(Crit::Never)), 20_000.0 * 1.2 * def_factor(800.0));
}

#[test]
fn expected_crit_is_the_cr_weighted_average() {
    // 1 + 0,2 + 0,4 × 1,5 = 1,8.
    close(
        hit(&input(Crit::Expected(0.4))),
        20_000.0 * 1.8 * def_factor(800.0),
    );
    close(hit(&input(Crit::Expected(1.0))), hit(&input(Crit::Always)));
    close(hit(&input(Crit::Expected(0.0))), hit(&input(Crit::Never)));
}

#[test]
fn additional_damage_skips_crit_def_and_variance() {
    let plain = HitInput {
        variance: 1.028,
        ..input(Crit::Always)
    };
    let more = HitInput {
        additional: 300.0,
        ..plain
    };
    // + 300 par coup, 2 coups : 600, quoi que valent crit, DEF et variance.
    close(hit(&more) - hit(&plain), 600.0);
}

#[test]
fn element_damage_is_one_additive_term() {
    let base = hit(&input(Crit::Never));
    let boosted = hit(&HitInput {
        dmg_pct: 0.3,
        ..input(Crit::Never)
    });
    close(boosted, base * 1.3);
}

#[test]
fn element_cr_is_plus_or_minus_fifteen() {
    close(element_cr("Wind", "Water"), 15.0);
    close(element_cr("Water", "Wind"), -15.0);
    close(element_cr("Fire", "Pure"), 0.0);
}

fn monster() -> Monster {
    Monster {
        unit_id: 1,
        master_id: 14105,
        level: 40,
        stars: 6,
        element: 3, // Vent
        base: [10000.0, 900.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        skills: vec![(5505, 2), (5510, 3), (5515, 4)],
    }
}

#[test]
fn a_dungeon_member_under_the_cap_deals_the_non_critical_hit() {
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let m = monster();
    let mut c = DerivedCriteria {
        uses: vec![DamageUse {
            skill: DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap(),
            casts: 1,
            foes: vec![Foe {
                element: "Water".into(),
                ..Foe::unknown()
            }],
        }],
        crit_capped: true,
        ..DerivedCriteria::default()
    };
    let mut sheet = m.base;
    sheet[Sheet::Cr] = 70.0;
    sheet[Sheet::Cd] = 100.0;
    let at = |c: &DerivedCriteria, sheet: &_| c.values(&m, sheet, 100.0)[0];
    // Vent contre Eau : 70 + 15 = 85 < 100, jamais critique.
    let under = at(&c, &sheet);
    let mut never = c.clone();
    never.crit_capped = false;
    never.uses[0].foes[0].element.clear();
    sheet[Sheet::Cr] = 0.0;
    close(under, at(&never, &sheet));
    // Le lead comble les 15 points restants : critique.
    sheet[Sheet::Cr] = 70.0;
    c.lead_cr = 15.0;
    let capped = at(&c, &sheet);
    c.assume_crit = true;
    close(capped, at(&c, &sheet));
    assert!(capped > under);
}
