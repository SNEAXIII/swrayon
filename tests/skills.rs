use swrayon::skills::{Formula, Skills, Vars};

/// Skills copiés de `/api/v2/skills/`, au format de l'API (`multiplier_formula_raw` en texte).
fn mini() -> Skills {
    Skills::load("tests/fixtures/mini_skills.json").unwrap()
}

const LUNA_S3: u32 = 5515;
const SHAMANN_S1: u32 = 2554;
const SHAMANN_S3: u32 = 2564;
/// Burn Soul : SPD de la cible.
const SPEED_SKILL: u32 = 10123010;
const FIXED_SKILL: u32 = 18606;
/// Thorn of Despair : un `^`.
const POWER_SKILL: u32 = 101426;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn luna_s3() {
    let skills = mini();
    let s = skills.get(LUNA_S3).unwrap();
    assert_eq!((s.slot, s.hits(), s.passive), (3, 1, false));
    assert_eq!(s.multiplier_formula, "7.2*{ATK} + 0.15*{Target MAX HP}");
    let vars = Vars {
        atk: 3000.0,
        target_hp: 238_620.0,
        ..Vars::default()
    };
    close(
        s.formula().unwrap().eval(&vars),
        7.2 * 3000.0 + 0.15 * 238_620.0,
    );
    close(s.damage_bonus(1), 0.0);
    close(s.damage_bonus(3), 0.2);
    // La dernière montée réduit le cooldown : elle ne compte pas.
    close(s.damage_bonus(4), 0.2);
}

#[test]
fn shamann_s1() {
    let skills = mini();
    let s = skills.get(SHAMANN_S1).unwrap();
    let vars = Vars {
        atk: 2000.0,
        spd: 200.0,
        ..Vars::default()
    };
    close(
        s.formula().unwrap().eval(&vars),
        2000.0 * (200.0 + 90.0) / 45.0,
    );
    close(s.damage_bonus(3), 0.2);
}

#[test]
fn speed_and_target_speed() {
    let skills = mini();
    let s = skills.get(SPEED_SKILL).unwrap();
    assert_eq!(
        s.multiplier_formula,
        "{ATK}*({SPD} + {Target SPD} + 225)/60"
    );
    let vars = Vars {
        atk: 2500.0,
        spd: 250.0,
        target_spd: 90.0,
        ..Vars::default()
    };
    close(
        s.formula().unwrap().eval(&vars),
        2500.0 * (250.0 + 90.0 + 225.0) / 60.0,
    );
}

#[test]
fn refuses_fixed_power_and_passive() {
    let skills = mini();
    let err = skills.get(FIXED_SKILL).unwrap().formula().unwrap_err();
    assert!(err.contains("FIXED"), "{err}");
    let err = skills.get(POWER_SKILL).unwrap().formula().unwrap_err();
    assert!(err.contains('^'), "{err}");
    let err = skills.get(SHAMANN_S3).unwrap().formula().unwrap_err();
    assert!(err.contains("no damage formula"), "{err}");
}

#[test]
fn refuses_unknown_and_non_monotone() {
    let parse = |raw: &str| Formula::parse(&serde_json::from_str::<Vec<_>>(raw).unwrap());
    let err = parse(r#"[["ATK", "*", 2], ["+"], ["ATTACK_CUR_HP", "*", 0.1]]"#).unwrap_err();
    assert!(err.contains("ATTACK_CUR_HP"), "{err}");
    let err = parse(r#"[["ATK", "*", 4], ["-"], ["DEF", "*", 1]]"#).unwrap_err();
    assert!(err.contains("monotone"), "{err}");
    let err = parse(r#"[["TARGET_TOT_HP", "/", "ATTACK_TOT_HP"]]"#).unwrap_err();
    assert!(err.contains("monotone"), "{err}");
    // Une soustraction sur la cible reste croissante pour le monstre.
    let f = parse(r#"[["ATK", "*", 3], ["-"], ["TARGET_DEF", "*", 0.5]]"#).unwrap();
    let vars = Vars {
        atk: 1000.0,
        target_def: 800.0,
        ..Vars::default()
    };
    close(f.eval(&vars), 3000.0 - 400.0);
}

#[test]
fn missing_cache_says_what_to_run() {
    let err = Skills::load("tests/fixtures/absent.json").unwrap_err();
    assert!(err.contains("swrayon bestiary"), "{err}");
}

#[test]
fn cache_round_trip() {
    let skills = mini();
    let path = std::env::temp_dir().join("swrayon-test-skills.json");
    skills.save(&path).unwrap();
    let back = Skills::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(back, skills);
}

#[test]
fn log_concave_formulas() {
    let skills = mini();
    for id in [LUNA_S3, SHAMANN_S1, SPEED_SKILL] {
        assert!(
            skills.get(id).unwrap().formula().unwrap().is_log_concave(),
            "{id}"
        );
    }
    let parse = |raw: &str| Formula::parse(&serde_json::from_str::<Vec<_>>(raw).unwrap()).unwrap();
    // ATK × SPD + PV : somme d'un produit et d'un affine, log non concave en général.
    let mixed = parse(
        r#"[["ATK", "*", 1], ["*"], ["ATTACK_SPEED", "*", 1], ["+"], ["ATTACK_TOT_HP", "*", 1]]"#,
    );
    assert!(!mixed.is_log_concave());
}
