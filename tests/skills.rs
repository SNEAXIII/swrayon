use swrayon::skills::{Formula, Skill, Skills, Vars};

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
    let err = parse(r#"[["ATK", "*", 2], ["+"], ["DIE_RATE", "*", 0.1]]"#).unwrap_err();
    assert!(err.contains("DIE_RATE"), "{err}");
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

/// Luna S3 au format de l'API (effets imbriqués, `null` et `chance` à 0).
const API_SKILL: &str = r#"{
  "id": 863, "com2us_id": 5515, "name": "Dark Force", "slot": 3, "passive": false, "hits": 1,
  "multiplier_formula": "7.2*{ATK}",
  "multiplier_formula_raw": "[[\"ATK\", \"*\", 7.2]]",
  "cooltime": 4, "aoe": false,
  "effects": [
    {"effect": {"id": 33, "name": "Decrease ATB"}, "aoe": false, "single_target": true,
     "self_effect": false, "chance": 100, "on_crit": false, "on_death": false, "random": false,
     "quantity": 50, "all": false, "note": ""},
    {"effect": {"id": 17, "name": "Increase ATB"}, "aoe": false, "single_target": false,
     "self_effect": true, "chance": 0, "on_death": false, "quantity": null, "all": false,
     "note": "If at full HP"}
  ],
  "upgrades": [
    {"effect": "Damage +{0}%", "amount": 10},
    {"effect": "Damage +{0}%", "amount": 10},
    {"effect": "Cooltime Turn -{0}", "amount": 1}
  ]
}"#;

#[test]
fn api_skill_with_effects() {
    let s: Skill = serde_json::from_str(API_SKILL).unwrap();
    assert_eq!((s.id, s.cooltime, s.aoe), (863, Some(4), false));
    assert_eq!(s.cooltime_at_max(), Some(3));
    assert_eq!(s.effects.len(), 2);
    assert_eq!(s.effects[0].name, "Decrease ATB");
    assert_eq!(s.effects[0].chance, Some(100.0));
    assert_eq!(s.effects[0].quantity, Some(50.0));
    assert!(s.effects[0].single_target);
    assert!(s.effects[1].self_effect);
    assert_eq!(s.effects[1].note.as_deref(), Some("If at full HP"));
    // Le cache écrit les effets à plat et se relit à l'identique.
    let back: Skill = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back, s);
    assert!(Skills(vec![s]).has_effects());
}

#[test]
fn old_skill_without_new_fields() {
    let skills = mini();
    let s = skills.get(LUNA_S3).unwrap();
    assert_eq!((s.id, s.cooltime, s.aoe), (0, None, false));
    assert!(s.effects.is_empty());
    assert_eq!(s.cooltime_at_max(), None);
    assert!(!skills.has_effects());
}

#[test]
fn teshar_s2_uses_target_hp_rate() {
    let terms: Vec<Vec<serde_json::Value>> =
        serde_json::from_str(r#"[["ATK","*",1.0],["*"],["TARGET_CUR_HP_RATE","*",4.0,"+",5.0]]"#)
            .unwrap();
    let f = Formula::parse(&terms).unwrap();
    assert!(f.uses_combat_vars());
    let vars = |rate| Vars {
        atk: 1000.0,
        target_cur_hp_rate: rate,
        ..Vars::default()
    };
    close(f.eval(&vars(1.0)), 9000.0);
    close(f.eval(&vars(0.0)), 5000.0);
}

#[test]
fn optimizer_accepts_combat_formula_and_refuses_unknown_vars() {
    let mut s: Skill = serde_json::from_str(API_SKILL).unwrap();
    s.multiplier_formula_raw =
        serde_json::from_str(r#"[["ATK","*",1.0],["*"],["TARGET_CUR_HP_RATE","*",4.0,"+",5.0]]"#)
            .unwrap();
    let m = swrayon::export::Monster {
        unit_id: 1,
        master_id: 1,
        level: 40,
        stars: 6,
        element: 1,
        base: [0.0; 8],
        skills: vec![],
    };
    // Les PV actuels sont lus à PV pleins par `DerivedCriteria::values`.
    assert!(swrayon::derived::DamageSkill::new(&s, &m).is_ok());
    s.multiplier_formula_raw =
        serde_json::from_str(r#"[["ATK","*",1.0],["*"],["TARGET_MOOD","*",4.0]]"#).unwrap();
    let err = swrayon::derived::DamageSkill::new(&s, &m).unwrap_err();
    assert!(err.contains("TARGET_MOOD"), "{err}");
}

#[test]
fn not_max_lists_the_skills_below_their_max_level() {
    let skills = mini();
    // Luna S3 a 3 montées : niveau max 4.
    assert_eq!(skills.get(LUNA_S3).unwrap().max_level(), 4);
    assert_eq!(skills.not_max(&[(LUNA_S3, 3)]), ["S3 3/4"]);
    assert!(skills.not_max(&[(LUNA_S3, 4)]).is_empty());
    // Un id inconnu du cache est ignoré.
    assert!(skills.not_max(&[(1, 1)]).is_empty());
}
