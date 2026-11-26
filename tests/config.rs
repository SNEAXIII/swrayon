use swrayon::bestiary::{Bestiary, Entry};
use swrayon::config;
use swrayon::export::{Account, Monster};

const FIXTURE: &str = "tests/fixtures/criteres.toml";

fn account() -> Account {
    let monster = |unit_id, master_id| Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element: 2,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        artifact: [0.0; 8],
        skills: Vec::new(),
    };
    Account {
        monsters: vec![
            monster(1, 14105),
            monster(2, 90001),
            monster(3, 13413),
            monster(4, 90002),
        ],
        runes: Vec::new(),
    }
}

fn bestiary() -> Bestiary {
    let entry = |com2us_id, name: &str| Entry {
        com2us_id,
        name: name.into(),
        element: "Fire".into(),
        lead: None,
    };
    Bestiary(vec![
        entry(14105, "Rica"),
        entry(90001, "Pyro"),
        entry(13413, "Lushen"),
        entry(90002, "Veromos"),
    ])
}

#[test]
fn read_write_read_round_trips_and_resolves_like_parse() {
    let original = config::read(FIXTURE).unwrap();
    assert_eq!(original.monstre.len(), 3);

    let dir = std::env::temp_dir().join(format!("swrayon-config-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("criteres.toml");
    config::write(&path, &original).unwrap();
    let again = config::read(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(again, original);

    let (account, bestiary) = (account(), bestiary());
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let parsed = config::parse(&text, &account, &bestiary).unwrap();
    let resolved = config::resolve(&again, &account, &bestiary).unwrap();
    assert_eq!(format!("{resolved:?}"), format!("{parsed:?}"));
}

#[test]
fn write_omits_empty_fields() {
    let file = config::CriteriaFile {
        monstre: vec![config::MonsterEntry {
            nom: "Rica".into(),
            priorite: Some(1),
            ..Default::default()
        }],
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("swrayon-omit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("criteres.toml");
    config::write(&path, &file).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let again = config::read(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(again, file);
    for absent in [
        "exclus",
        "equipe",
        "unit_id",
        "sets",
        "slot2",
        "poids",
        "speed_tune",
    ] {
        assert!(!text.contains(absent), "{absent} écrit :\n{text}");
    }
}

#[test]
fn removing_a_monster_drops_its_references() {
    let mut file = config::read(FIXTURE).unwrap();
    file.remove_monster(1); // Rica : membre, lead, speed tune
    let team = &file.equipe[0];
    assert_eq!(team.membres, ["Pyro"]);
    assert_eq!(team.lead, None);
    assert!(team.speed_tune.is_empty());
    config::resolve(&file, &account(), &bestiary()).unwrap();
}

#[test]
fn removing_a_team_member_drops_its_references() {
    let mut team = config::TeamEntry {
        nom: "giants".into(),
        lead: Some("Jamire".into()),
        membres: vec!["Belladeon".into(), "Jamire".into(), "Lushen".into()],
        speed_tune: vec![
            "Belladeon >= Jamire + 3".into(),
            "Belladeon >= Lushen".into(),
            "jamire >= 170".into(),
            "illisible".into(),
        ],
        boosts: vec![
            "Jamire -> tous".into(),
            "Belladeon -> Jamire".into(),
            "Belladeon -> Lushen".into(),
        ],
        ..config::TeamEntry::default()
    };
    team.remove_member(" jamire ");
    assert_eq!(team.membres, ["Belladeon", "Lushen"]);
    assert_eq!(team.lead, None);
    assert_eq!(team.speed_tune, ["Belladeon >= Lushen", "illisible"]);
    assert_eq!(team.boosts, ["Belladeon -> Lushen"]);
}
