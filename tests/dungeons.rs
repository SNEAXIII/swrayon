use swrayon::dungeons::{Dungeons, Enemy};

fn mini() -> Dungeons {
    Dungeons::load("tests/fixtures/mini_donjons.json").unwrap()
}

#[test]
fn gb12_summary() {
    let d = mini();
    let s = d.floor("Giant's Keep B12").unwrap().summary().unwrap();
    assert_eq!(s.fastest_trash, Some(169));
    let mini_boss = s.mini_boss.unwrap();
    assert_eq!((mini_boss.name.as_str(), mini_boss.spd), ("Kuhn", 164));
    assert_eq!(
        s.boss,
        Enemy {
            name: "Ancient Giant".into(),
            hp: 238_620,
            def: 2_208,
            spd: 90,
            res: 69,
            element: String::new(),
            ..Enemy::default()
        }
    );
    // Cap d'accu : la RES max de toutes les vagues (les Golems de la vague 2), pas celle du boss.
    assert_eq!(s.max_res, 70);
}

#[test]
fn floor_needs_exact_name() {
    let d = mini();
    assert!(d.floor("Giant's Keep B11").is_none());
    assert!(d.floor("giant's keep b12").is_none());
}

#[test]
fn no_mini_boss_without_big_trash() {
    let enemy = |name: &str, hp, spd| Enemy {
        name: name.into(),
        hp,
        def: 500,
        spd,
        res: 15,
        element: String::new(),
        ..Enemy::default()
    };
    let floor = swrayon::dungeons::Floor {
        name: "Test B1".into(),
        waves: vec![
            vec![enemy("A", 1000, 120), enemy("B", 1200, 130)],
            vec![
                enemy("Tower Pure", 9_000_000, 200),
                enemy("Boss", 50_000, 100),
            ],
        ],
    };
    let s = floor.summary().unwrap();
    assert_eq!(s.fastest_trash, Some(130));
    assert_eq!(s.mini_boss, None);
    assert_eq!(s.boss.name, "Boss");
}

#[test]
fn missing_cache_says_what_to_run() {
    let err = Dungeons::load("tests/fixtures/absent.json").unwrap_err();
    assert!(err.contains("swrayon bestiary"), "{err}");
}

/// Les étages figés dans le code : Cairos d'après SWARFARM, et le Rift Raid R5 écrit à la main.
#[test]
fn bundled_floors() {
    let d = Dungeons::bundled();
    let r5 = d.floor("Rift Raid R5").unwrap().summary().unwrap();
    assert_eq!(
        (
            r5.boss.hp,
            r5.boss.def,
            r5.boss.spd,
            r5.boss.res,
            r5.max_res
        ),
        (832_185, 2_670, 192, 30, 30)
    );
    let s = d.floor("Giant's Keep B12").unwrap().summary().unwrap();
    assert_eq!(s.max_res, 70);
    assert_eq!(s.fastest_trash, Some(169));
    assert_eq!(s.mini_boss.unwrap().name, "Kuhn");
    assert_eq!(
        (s.boss.name.as_str(), s.boss.hp),
        ("Ancient Giant", 238_620)
    );
}

/// Giant's Keep B12, vague 2 : Kuhn a une ATK et des skills (ids com2us).
#[test]
fn bundled_enemies_have_atk_and_skills() {
    let d = Dungeons::bundled();
    let floor = d.floor("Giant's Keep B12").unwrap();
    let kuhn = floor.waves[1].iter().find(|e| e.name == "Kuhn").unwrap();
    assert!(kuhn.atk > 0, "{kuhn:?}");
    assert!(!kuhn.skills.is_empty(), "{kuhn:?}");
}

/// Un vieux `dungeons.json` sans `atk`, `crit_bonus` ni `skills` se lit encore.
#[test]
fn old_cache_without_new_fields_loads() {
    let old = r#"[{"name":"T B1","waves":[[{"name":"A","hp":1,"def":2,"spd":3,"res":4}]]}]"#;
    let d: Dungeons = serde_json::from_str(old).unwrap();
    let e = &d.0[0].waves[0][0];
    assert_eq!((e.atk, e.crit_bonus, e.skills.len()), (0, 0, 0));
}
