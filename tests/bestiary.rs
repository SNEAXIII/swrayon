use swrayon::bestiary::{Bestiary, Lead};

fn mini() -> Bestiary {
    Bestiary::load("tests/fixtures/mini_bestiary.json").unwrap()
}

#[test]
fn name_and_lead() {
    let b = mini();
    assert_eq!(b.name(13413), Some("Lushen"));
    assert_eq!(b.name(1), None);
    assert_eq!(
        b.lead(14105),
        Some(&Lead {
            stat: "Attack Speed".into(),
            amount: 24.0,
            area: "Element".into(),
            element: Some("Fire".into()),
        })
    );
    assert_eq!(b.lead(13413).unwrap().area, "Dungeon");
    assert_eq!(b.lead(22915), None);
}

#[test]
fn find_ignores_case() {
    let b = mini();
    assert_eq!(b.find("lushen"), vec![13413]);
    assert_eq!(b.find("BELLADEON"), vec![11014, 11034]);
    assert!(b.find("Bel").is_empty());
}

#[test]
fn missing_cache_says_what_to_run() {
    let err = Bestiary::load("tests/fixtures/absent.json").unwrap_err();
    assert!(err.contains("swrayon bestiaire"), "{err}");
}

#[test]
fn reads_swarfarm_shape() {
    let api = r#"[{"com2us_id": 13413, "name": "Lushen", "element": "Wind", "archetype": "Attack",
        "leader_skill": {"id": 9, "attribute": "Attack Power", "amount": 33, "area": "Dungeon", "element": null}}]"#;
    let b: Bestiary = serde_json::from_str(api).unwrap();
    assert_eq!(b.lead(13413).unwrap().stat, "Attack Power");
}
