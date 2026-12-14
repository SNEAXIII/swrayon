use swrayon::bestiary::{Bestiary, Entry, Lead};
use swrayon::config::{self, Config};
use swrayon::derived::{DamageSkill, Derived};
use swrayon::dungeons::Dungeons;
use swrayon::export::{Account, Monster};
use swrayon::skills::Skills;
use swrayon::stats::Sheet;

const FIXTURE: &str = "tests/fixtures/criteria.toml";

fn account() -> Account {
    let monster = |unit_id, master_id| Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element: 2,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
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
        ..Default::default()
    }
}

fn bestiary() -> Bestiary {
    let entry = |com2us_id, name: &str| Entry {
        com2us_id,
        name: name.into(),
        element: "Fire".into(),
        lead: None,
        image_filename: String::new(),
        archetype: String::new(),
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
    assert_eq!(original.monsters.len(), 3);

    let dir = std::env::temp_dir().join(format!("swrayon-config-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("criteria.toml");
    config::write(&path, &original).unwrap();
    let again = config::read(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(again, original);

    let (account, bestiary) = (account(), bestiary());
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let parsed = config::parse(&text, &account, &bestiary).unwrap();
    let resolved = config::resolve(&again, &account, &bestiary, None, None).unwrap();
    assert_eq!(format!("{resolved:?}"), format!("{parsed:?}"));
}

#[test]
fn write_omits_empty_fields() {
    let file = config::CriteriaFile {
        monsters: vec![config::MonsterEntry {
            name: "Rica".into(),
            priority: Some(1),
            ..Default::default()
        }],
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("swrayon-omit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("criteria.toml");
    config::write(&path, &file).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let again = config::read(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(again, file);
    for absent in [
        "excluded",
        "team",
        "unit_id",
        "sets",
        "slot2",
        "weights",
        "speed_tune",
    ] {
        assert!(!text.contains(absent), "{absent} written:\n{text}");
    }
}

#[test]
fn removing_a_monster_drops_its_references() {
    let mut file = config::read(FIXTURE).unwrap();
    file.remove_monster(1); // Rica : membre, lead, speed tune
    let team = &file.teams[0];
    assert_eq!(team.members, ["Pyro"]);
    assert_eq!(team.lead, None);
    assert!(team.speed_tune.is_empty());
    config::resolve(&file, &account(), &bestiary(), None, None).unwrap();
}

#[test]
fn removing_a_team_member_drops_its_references() {
    let mut team = config::TeamEntry {
        name: "giants".into(),
        lead: Some("Jamire".into()),
        members: vec!["Belladeon".into(), "Jamire".into(), "Lushen".into()],
        speed_tune: vec![
            "Belladeon >= Jamire + 3".into(),
            "Belladeon >= Lushen".into(),
            "jamire >= 170".into(),
            "illisible".into(),
        ],
        boosts: vec![
            "Jamire -> all".into(),
            "Belladeon -> Jamire".into(),
            "Belladeon -> Lushen".into(),
        ],
        ..config::TeamEntry::default()
    };
    team.remove_member(" jamire ");
    assert_eq!(team.members, ["Belladeon", "Lushen"]);
    assert_eq!(team.lead, None);
    assert_eq!(team.speed_tune, ["Belladeon >= Lushen", "illisible"]);
    assert_eq!(team.boosts, ["Belladeon -> Lushen"]);
}

// Stats dérivées, donjon d'équipe et caps, sur les fixtures SWARFARM.

/// Shamann (skills 2554, 2559, 2564 : S3 passif) et Gourd (seul skill : une formule FIXED).
fn derived_account() -> Account {
    let monster = |unit_id, master_id, skills| Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element: 2,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        skills,
    };
    Account {
        monsters: vec![
            monster(1, 90003, vec![(2554, 1), (2559, 2), (2564, 1)]),
            monster(2, 90004, vec![(18606, 1)]),
            // S1 soigne, S2 lit les PV du lanceur, S3 touche tous les ennemis.
            monster(3, 90005, vec![(2572, 1), (2571, 1), (2570, 1)]),
        ],
        runes: Vec::new(),
        ..Default::default()
    }
}

fn derived_bestiary() -> Bestiary {
    Bestiary(vec![
        Entry {
            com2us_id: 90003,
            name: "Shamann".into(),
            element: "Fire".into(),
            lead: Some(Lead {
                stat: "Attack Power".into(),
                amount: 30.0,
                area: "Dungeon".into(),
                element: None,
            }),
            image_filename: String::new(),
            archetype: String::new(),
        },
        Entry {
            com2us_id: 90004,
            name: "Gourd".into(),
            element: "Fire".into(),
            lead: None,
            image_filename: String::new(),
            archetype: String::new(),
        },
        Entry {
            com2us_id: 90005,
            name: "Whirler".into(),
            element: "Fire".into(),
            lead: None,
            image_filename: String::new(),
            archetype: String::new(),
        },
    ])
}

fn resolve_derived(toml: &str) -> Result<Config, String> {
    let raw: config::CriteriaFile = toml::from_str(toml).unwrap();
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let dungeons = Dungeons::load("tests/fixtures/mini_donjons.json").unwrap();
    config::resolve(
        &raw,
        &derived_account(),
        &derived_bestiary(),
        Some(&skills),
        Some(&dungeons),
    )
}

const SHAMANN_DMG: &str = "[[monster]]
name = \"Shamann\"
priority = 1
assume_crit = true
weights = { DMG = 1 }
";

#[test]
fn shamann_defaults_to_s2_and_warns_without_target() {
    let config = resolve_derived(SHAMANN_DMG).unwrap();
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let account = derived_account();
    let s2 = DamageSkill::new(skills.get(2559).unwrap(), &account.monsters[0]).unwrap();
    let d = &config.targets[0].criteria.derived;
    assert_eq!(d.uses.len(), 1);
    assert_eq!((&d.uses[0].skill, d.uses[0].casts), (&s2, 1));
    // Poids DMG → poids de fiche selon l'apport d'un roll ; sans cible, les PV de la cible
    // comptent 0 : l'ATK prend le poids entier, le CD un peu moins, les PV rien.
    assert_eq!(d.weights, [0.0; 3]);
    let w = &config.targets[0].criteria.weights;
    assert_eq!((w[Sheet::Atk], w[Sheet::Hp]), (1.0, 0.0));
    assert!(w[Sheet::Cd] > 0.5 && w[Sheet::Cd] < 1.0, "{w:?}");
    assert_eq!((d.uses[0].foes[0].hp, d.uses[0].foes[0].def), (0.0, 800.0));
    // Tours et guilde ; ATK +21 % pour l'élément.
    assert_eq!(d.combat_pct, [25.0, 46.0, 25.0]);
    assert_eq!(d.cd_points, 25.0);
    assert!(d.without[0] > 0.0, "{d:?}");
    assert_eq!(config.warnings.len(), 1, "{:?}", config.warnings);
    assert!(config.warnings[0].contains("Shamann"));

    // Sans assume_crit, DMG est la moyenne : le CR prend du poids (0 en tout crit).
    let avg = resolve_derived(&SHAMANN_DMG.replace(
        "assume_crit = true
",
        "",
    ))
    .unwrap();
    let w = &avg.targets[0].criteria.weights;
    assert!(w[Sheet::Cr] > 0.5, "{w:?}");

    let s1 = resolve_derived(&format!(
        "{SHAMANN_DMG}skill = 1
"
    ))
    .unwrap();
    let s1 = s1.targets[0].criteria.derived.uses[0].skill.clone();
    let expected = DamageSkill::new(skills.get(2554).unwrap(), &account.monsters[0]).unwrap();
    assert_eq!(s1, expected);
}

#[test]
fn team_dungeon_gives_enemies_target_and_lead() {
    let team = "[[team]]
name = \"gb\"
content = \"dungeon\"
lead = \"Shamann\"
                members = [\"Shamann\"]
dungeon = \"Giant's Keep B12\"
";
    let config = resolve_derived(&format!("{SHAMANN_DMG}{team}")).unwrap();
    assert_eq!(config.teams[0].enemies, [169, 164, 90]);
    let d = &config.targets[0].criteria.derived;
    let foe = &d.uses[0].foes[0];
    assert_eq!((foe.hp, foe.def, foe.spd), (238620.0, 2208.0, 90.0));
    assert_eq!(d.combat_pct, [25.0, 76.0, 25.0]);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
    // Contre le boss de GB12, les PV de la cible dominent le S2 : le CD prend le poids entier.
    let w = &config.targets[0].criteria.weights;
    assert_eq!(w[Sheet::Cd], 1.0);
    assert!(w[Sheet::Atk] < 0.5, "{w:?}");

    // Un `ennemis` et une `cible` écrits l'emportent.
    let config = resolve_derived(&format!(
        "{SHAMANN_DMG}{team}enemies = [100]
target = {{ hp = 1000 }}
"
    ))
    .unwrap();
    assert_eq!(config.teams[0].enemies, [100]);
    let d = &config.targets[0].criteria.derived;
    assert_eq!(
        (d.uses[0].foes[0].hp, d.uses[0].foes[0].def),
        (1000.0, 800.0)
    );

    let err = resolve_derived(&format!("{SHAMANN_DMG}{}", team.replace("B12", "B99"))).unwrap_err();
    assert!(err.contains("unknown dungeon"), "{err}");
}

/// En donjon, un coup ne crite qu'au cap. Shamann est nu (CR 15) : sans `cap_crit`, il ne crite
/// pas et le CD ne vaut rien ; avec, le build aura le CR du cap, et le CD compte comme en tout
/// crit.
#[test]
fn cap_crit_gives_cd_its_weight_on_a_bare_monster() {
    let team = "[[team]]
name = \"gb\"
content = \"dungeon\"
members = [\"Shamann\"]
dungeon = \"Giant's Keep B12\"
";
    let bare = SHAMANN_DMG.replace("assume_crit = true\n", "");
    let weights = |toml: &str| resolve_derived(toml).unwrap().targets[0].criteria.weights;

    let w = weights(&format!("{bare}{team}"));
    assert_eq!(w[Sheet::Cd], 0.0, "{w:?}");
    let w = weights(&format!("{bare}cap_crit = true\n{team}"));
    assert_eq!(w[Sheet::Cd], 1.0, "{w:?}");
}

/// `target_hp = "low"` : cibles à 30 % de PV, ou au `low_hp` de l'équipe ; absent, PV pleins.
#[test]
fn target_hp_low_follows_the_team_low_hp() {
    let team = "[[team]]
name = \"gb\"
content = \"dungeon\"
members = [\"Shamann\"]
dungeon = \"Giant's Keep B12\"
";
    let target = |toml: &str| {
        resolve_derived(toml).unwrap().targets[0]
            .criteria
            .derived
            .target_low_hp
    };
    assert_eq!(target(&format!("{SHAMANN_DMG}{team}")), None);
    let low = format!("{SHAMANN_DMG}target_hp = \"low\"\n");
    assert_eq!(target(&format!("{low}{team}")), Some(30.0));
    assert_eq!(target(&format!("{low}{team}low_hp = 40\n")), Some(40.0));
}

#[test]
fn caps_on_the_team_dungeon() {
    let monster = "[[monster]]
name = \"Shamann\"
priority = 1
cap_acc = true
cap_crit = true
weights = { ACC = 2, CR = 1, ATK = 1 }
";
    let team = "[[team]]
name = \"gb\"
content = \"dungeon\"
members = [\"Shamann\"]
                dungeon = \"Giant's Keep B12\"
";
    let raw: config::CriteriaFile = toml::from_str(&format!("{monster}{team}")).unwrap();
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let mut dungeons = Dungeons::load("tests/fixtures/mini_donjons.json").unwrap();
    let resolve = |d: &Dungeons| {
        config::resolve(
            &raw,
            &derived_account(),
            &derived_bestiary(),
            Some(&skills),
            Some(d),
        )
        .unwrap()
    };

    // Fixture sans éléments : pas de bonus d'avantage, CR 100 ; RES max 70 (Golems) → ACC 55.
    let config = resolve(&dungeons);
    let c = &config.targets[0].criteria;
    assert_eq!(c.min[Sheet::Acc], Some(55.0));
    assert_eq!(c.min[Sheet::Cr], Some(100.0));
    // Poids gardés, plafonnés au cap : au-delà, ACC et CR ne rapportent plus rien.
    assert_eq!((c.weights[Sheet::Acc], c.weights[Sheet::Cr]), (2.0, 1.0));
    assert_eq!(
        (c.score_cap[Sheet::Acc], c.score_cap[Sheet::Cr]),
        (Some(55.0), Some(100.0))
    );
    assert_eq!(c.weights[Sheet::Atk], 1.0);
    assert_eq!(c.derived.boss_res, Some(70.0));

    // Shamann est Feu : avantage sur un donjon tout Vent (+15) ; un seul ennemi Eau l'annule.
    for e in dungeons
        .0
        .iter_mut()
        .flat_map(|f| f.waves.iter_mut().flatten())
    {
        e.element = "Wind".into();
    }
    assert_eq!(
        resolve(&dungeons).targets[0].criteria.min[Sheet::Cr],
        Some(85.0)
    );
    // Les cristaux Pure ne comptent pas ; un ennemi Eau, si.
    dungeons.0[0].waves[0][0].element = "Pure".into();
    assert_eq!(
        resolve(&dungeons).targets[0].criteria.min[Sheet::Cr],
        Some(85.0)
    );
    dungeons.0[0].waves[0][1].element = "Water".into();
    assert_eq!(
        resolve(&dungeons).targets[0].criteria.min[Sheet::Cr],
        Some(100.0)
    );

    // Boss seul : sa RES (69) et son élément ; le Golem Eau ne compte plus.
    let raw_boss: config::CriteriaFile = toml::from_str(&format!(
        "{monster}cap_boss = true
{team}"
    ))
    .unwrap();
    let c = config::resolve(
        &raw_boss,
        &derived_account(),
        &derived_bestiary(),
        Some(&skills),
        Some(&dungeons),
    )
    .unwrap()
    .targets
    .remove(0)
    .criteria;
    assert_eq!(c.min[Sheet::Acc], Some(54.0));
    assert_eq!(c.min[Sheet::Cr], Some(85.0));

    // Sans donjon d'équipe : avertissement, aucun minimum posé.
    let config = resolve_derived(monster).unwrap();
    assert_eq!(config.targets[0].criteria.min[Sheet::Acc], None);
    assert!(
        config.warnings.iter().any(|w| w.contains("cap_acc")),
        "{:?}",
        config.warnings
    );
}

#[test]
fn refuses_set_combination_over_six_runes() {
    let err = resolve_derived(&format!(
        "{SHAMANN_DMG}sets = [[\"Rage\", \"Swift\"]]
"
    ))
    .unwrap_err();
    assert!(
        err.contains("Rage + Swift needs more than 6 runes"),
        "{err}"
    );
    resolve_derived(&format!(
        "{SHAMANN_DMG}sets = [[\"Rage\", \"Blade\"]]
"
    ))
    .unwrap();
}

#[test]
fn refuses_max_dmg_and_dmg_without_usable_skill() {
    let err = resolve_derived(&format!(
        "{SHAMANN_DMG}max = {{ DMG = 1000 }}
"
    ))
    .unwrap_err();
    assert!(err.contains("max.DMG"), "{err}");

    let gourd = "[[monster]]
name = \"Gourd\"
priority = 1
weights = { DMG = 1 }
";
    let err = resolve_derived(gourd).unwrap_err();
    assert!(
        err.contains("DMG without a supported damage skill for Gourd"),
        "{err}"
    );
    let err = resolve_derived(&format!(
        "{gourd}skill = 2
"
    ))
    .unwrap_err();
    assert!(err.contains("FIXED"), "{err}");
}

#[test]
fn new_fields_round_trip() {
    let text = "[[monster]]
name = \"Shamann\"
priority = 1
cap_acc = true
                skill = 2
min = { EHP = 50000 }
weights = { DMG = 1, EHP_D = 2 }
                [[team]]
name = \"gb\"
content = \"dungeon\"
members = [\"Shamann\"]
                dungeon = \"Giant's Keep B12\"
target = { hp = 1000, def = 500 }
";
    let original: config::CriteriaFile = toml::from_str(text).unwrap();
    assert_eq!(original.monsters[0].skill, Some(2));
    assert_eq!(
        original.teams[0].target,
        Some(config::DamageTarget {
            hp: 1000.0,
            def: Some(500.0)
        })
    );
    let dir = std::env::temp_dir().join(format!("swrayon-derived-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("criteria.toml");
    config::write(&path, &original).unwrap();
    let again = config::read(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(again, original);
    resolve_derived(text).unwrap();
}

/// Les anciennes clés et valeurs françaises restent lues : un vieux TOML donne les mêmes critères.
#[test]
fn french_keys_are_aliases() {
    let french = "seuil_amelioration = 9
bonus_vitesse = 20
mode = \"glouton\"
exclus = [\"Tarq\"]
[[monstre]]
nom = \"Rica\"
priorite = 1
runage = \"garder\"
poids = { SPD = 1 }
[[equipe]]
nom = \"gb\"
contenu = \"arene\"
membres = [\"Rica\"]
ennemis = [100]
donjon = \"Giant's Keep B12\"
boosts = [\"Rica -> tous\"]
cible = { pv = 1000 }
";
    let english = "min_upgrade = 9
speed_bonus = 20
mode = \"priority\"
excluded = [\"Tarq\"]
[[monster]]
name = \"Rica\"
priority = 1
rune_mode = \"keep\"
weights = { SPD = 1 }
[[team]]
name = \"gb\"
content = \"arena\"
members = [\"Rica\"]
enemies = [100]
dungeon = \"Giant's Keep B12\"
boosts = [\"Rica -> tous\"]
target = { hp = 1000 }
";
    let a: config::CriteriaFile = toml::from_str(french).unwrap();
    let b: config::CriteriaFile = toml::from_str(english).unwrap();
    assert_eq!(a, b);
}

/// En raid, les leads de toutes les équipes `raid` s'appliquent à tous leurs membres ; sans
/// donjon, `cap_crit` vise 100 % moins le lead CR (cible neutre).
#[test]
fn raid_leads_apply_to_every_raid_team() {
    let lead = |amount: f64, area: &str, element: Option<&str>| Lead {
        stat: "Critical Rate".into(),
        amount,
        area: area.into(),
        element: element.map(Into::into),
    };
    let bestiary = Bestiary(vec![
        Entry {
            com2us_id: 90003,
            name: "Shamann".into(),
            element: "Fire".into(),
            lead: Some(lead(19.0, "General", None)),
            image_filename: String::new(),
            archetype: String::new(),
        },
        Entry {
            com2us_id: 90004,
            name: "Gourd".into(),
            element: "Fire".into(),
            lead: Some(lead(23.0, "Element", Some("Fire"))),
            image_filename: String::new(),
            archetype: String::new(),
        },
    ]);
    let cr = |content: &str| {
        let text = format!(
            "[[monster]]
name = \"Shamann\"
weights = {{ SPD = 1 }}
priority = 1
cap_crit = true
[[monster]]
name = \"Gourd\"
weights = {{ SPD = 1 }}
priority = 2
cap_crit = true
[[team]]
name = \"a\"
content = \"{content}\"
lead = \"Shamann\"
members = [\"Shamann\"]
[[team]]
name = \"b\"
content = \"{content}\"
lead = \"Gourd\"
members = [\"Gourd\"]
"
        );
        let raw: config::CriteriaFile = toml::from_str(&text).unwrap();
        let config = config::resolve(&raw, &derived_account(), &bestiary, None, None).unwrap();
        config
            .targets
            .iter()
            .map(|t| t.criteria.min[Sheet::Cr])
            .collect::<Vec<_>>()
    };
    // Raid : 19 + 23 (les deux sont Feu) pour chacun.
    assert_eq!(cr("raid"), [Some(58.0), Some(58.0)]);
    // Hors raid : chacun son lead.
    assert_eq!(cr("general"), [Some(81.0), Some(77.0)]);
}

/// `atk_buff` multiplie l'ATK totale de combat des membres par 1,5 : la part ATK du S2 de Shamann
/// grossit face aux PV du boss, donc le poids DMG penche un peu plus vers ATK.
#[test]
fn atk_buff_adds_half_base_atk_in_combat() {
    let team = |buff: &str| {
        format!(
            "{SHAMANN_DMG}[[team]]
name = \"gb\"
content = \"dungeon\"
members = [\"Shamann\"]
dungeon = \"Giant's Keep B12\"
{buff}"
        )
    };
    let plain = resolve_derived(&team("")).unwrap();
    let buffed = resolve_derived(&team("atk_buff = true\n")).unwrap();
    let (p, b) = (&plain.targets[0].criteria, &buffed.targets[0].criteria);
    assert!(b.derived.atk_buff && !p.derived.atk_buff);
    assert_eq!(b.derived.combat_pct, p.derived.combat_pct);
    assert!(b.derived.without[0] > p.derived.without[0]);
    assert!(
        b.weights[Sheet::Atk] > p.weights[Sheet::Atk],
        "{:?} {:?}",
        p.weights,
        b.weights
    );
}

/// Les sets Fight imposés aux membres donnent +8 % d'ATK de base par set à toute l'équipe (pas aux
/// autres équipes, même en raid) ; avec plusieurs combinaisons, celle qui en a le moins.
#[test]
fn required_fight_sets_boost_the_team_atk() {
    let text = |gourd_sets: &str, content: &str| {
        format!(
            "[[monster]]
name = \"Shamann\"
priority = 1
weights = {{ ATK = 1 }}
[[monster]]
name = \"Gourd\"
priority = 2
sets = {gourd_sets}
weights = {{ SPD = 1 }}
[[team]]
name = \"a\"
content = \"{content}\"
members = [\"Shamann\", \"Gourd\"]
"
        )
    };
    let atk_pct = |toml: String| {
        let c = resolve_derived(&toml).unwrap();
        c.targets
            .iter()
            .map(|t| t.criteria.derived.combat_pct[1])
            .collect::<Vec<_>>()
    };
    let none = atk_pct(text("[]", "dungeon"));
    let two = atk_pct(text("[[\"Fight\", \"Fight\", \"Will\"]]", "dungeon"));
    assert_eq!(two, [none[0] + 16.0, none[1] + 16.0]);
    // Deux combinaisons : la moins riche en Fight (1).
    let one = atk_pct(text(
        "[[\"Fight\", \"Fight\", \"Will\"], [\"Fight\", \"Rage\"]]",
        "dungeon",
    ));
    assert_eq!(one, [none[0] + 8.0, none[1] + 8.0]);
}

/// Determination et Enhance imposés : +8 % de DEF et de PV de base à toute l'équipe, comme Fight
/// pour l'ATK.
#[test]
fn required_determination_and_enhance_sets_boost_the_team() {
    let text = |gourd_sets: &str| {
        format!(
            "[[monster]]
name = \"Shamann\"
priority = 1
weights = {{ ATK = 1 }}
[[monster]]
name = \"Gourd\"
priority = 2
sets = {gourd_sets}
weights = {{ SPD = 1 }}
[[team]]
name = \"a\"
content = \"dungeon\"
members = [\"Shamann\", \"Gourd\"]
"
        )
    };
    let pct = |toml: String| {
        let c = resolve_derived(&toml).unwrap();
        c.targets
            .iter()
            .map(|t| t.criteria.derived.combat_pct)
            .collect::<Vec<_>>()
    };
    let none = pct(text("[]"));
    let sets = pct(text("[[\"Determination\", \"Enhance\", \"Will\"]]"));
    for (n, s) in none.iter().zip(&sets) {
        assert_eq!(*s, [n[0] + 8.0, n[1], n[2] + 8.0]);
    }
}

/// `after_boss` : vitesse de combat au plus SPD du boss − 1 ; en raid, pas d'ennemi simulé (pas de
/// cut à éviter).
#[test]
fn after_boss_caps_speed_and_raid_simulates_no_enemy() {
    let text = |content: &str| {
        format!(
            "{SHAMANN_DMG}[[team]]
name = \"gb\"
content = \"{content}\"
members = [\"Shamann\"]
dungeon = \"Giant's Keep B12\"
after_boss = true
"
        )
    };
    let dungeon = resolve_derived(&text("dungeon")).unwrap();
    // Boss GB12 à 90 : au plus 89 en vitesse de combat.
    assert_eq!(dungeon.targets[0].criteria.max[Sheet::Spd], Some(89.0));
    assert_eq!(dungeon.teams[0].enemies, [169, 164, 90]);
    let raid = resolve_derived(&text("raid")).unwrap();
    assert_eq!(raid.targets[0].criteria.max[Sheet::Spd], Some(89.0));
    assert!(raid.teams[0].enemies.is_empty());
}

/// Une SPD de fiche exacte (min = max) reste atteignable : le bonus fractionnaire (15,5 sur une
/// base 100) arrondit le maximum vers le haut, comme la vitesse de combat.
#[test]
fn exact_sheet_speed_does_not_cross() {
    let text = "speed_bonus = 15.5
[[monster]]
name = \"Shamann\"
weights = { SPD = 1 }
priority = 1
min = { SPD = 121 }
max = { SPD = 121 }
";
    let config = resolve_derived(text).unwrap();
    let c = &config.targets[0].criteria;
    // Fiche 121 → 136,5 → vitesse de combat 137.
    assert_eq!(
        (c.min[Sheet::Spd], c.max[Sheet::Spd]),
        (Some(136.5), Some(137.0))
    );
}

#[test]
fn from_runes_adds_the_base_to_sheet_bounds() {
    let toml = "[[monster]]
name = \"Shamann\"
weights = { SPD = 1 }
priority = 1
from_runes = [\"SPD\", \"HP\"]
min = { SPD = 160, CR = 70, DMG = 1000 }
max = { HP = 5000 }
";
    let c = &resolve_derived(toml).unwrap().targets[0].criteria;
    // Base 100 SPD, 15 CR, 10 000 PV ; SPD en vitesse de combat : + 15 % de bonus du compte.
    // DMG inchangé.
    assert_eq!(c.min[Sheet::Spd], Some(100.0 + 160.0 + 15.0));
    // CR hors `from_runes` : total, comme avant.
    assert_eq!(c.min[Sheet::Cr], Some(70.0));
    assert_eq!(c.max[Sheet::Hp], Some(15000.0));
    assert_eq!(c.derived.min[0], Some(1000.0));
    let err = resolve_derived(&toml.replace("\"HP\"]", "\"XX\"]")).unwrap_err();
    assert!(err.contains("from_runes"), "{err}");
}

const WHIRLER_TEAM: &str = "[[monster]]
name = \"Whirler\"
priority = 1
assume_crit = true
weights = { DMG = 1 }

[[monster]]
name = \"Shamann\"
priority = 2
skill = 1
weights = { DMG = 1 }

[[team]]
name = \"gb\"
content = \"dungeon\"
dungeon = \"Giant's Keep B12\"
members = [\"Whirler\", \"Shamann\"]

[team.script]
Whirler = [\"S1\", \"S2\", \"S3\"]

[[team.wave]]
wave = 1
turns = [\"Whirler S3 -> Golem 1\", \"Whirler -> Golem 1\", \
    \"Shamann S1 -> Golem 2\",\n \"Shamann S1 -> Whirler\"]

[[team.wave]]
wave = 2
turns = [\"Whirler S3 -> Kuhn\", \"Whirler S1 -> Kuhn\", \"Whirler S2 -> Kuhn\"]
";

#[test]
fn turns_give_the_uses_of_a_member() {
    let config = resolve_derived(WHIRLER_TEAM).unwrap();
    // Wave 1 : 2 crystals (23 670 PV) and 2 golems (26 235 PV) ; wave 2 : Golem, Kuhn, Golem.
    let hp = |u: &swrayon::derived::DamageUse| u.foes.iter().map(|f| f.hp).collect::<Vec<_>>();
    let w = &config.targets[0].criteria.derived;
    let slots: Vec<_> = w.uses.iter().map(|u| (u.skill.slot, u.casts)).collect();
    // S3 AoE en vague 1 (les 4 ennemis), puis S2 (la priorité qui a une formule, S1 soigne) sur
    // Golem 1, puis S3 AoE en vague 2 (les 3), S2 sur Kuhn ; S1 explicite soigne : rien.
    assert_eq!(slots, [(3, 1), (2, 1), (3, 1), (2, 1)]);
    assert_eq!(hp(&w.uses[0]), [23670.0, 26235.0, 26235.0, 23670.0]);
    assert_eq!(hp(&w.uses[1]), [26235.0]);
    assert_eq!(hp(&w.uses[2]), [31365.0, 94305.0, 31365.0]);
    assert_eq!(hp(&w.uses[3]), [94305.0]);
    assert_eq!(w.uses[1].foes[0].def, 1590.0);
    assert!(w.uses[0].skill.aoe && !w.uses[1].skill.aoe);
    assert_eq!(w.uses_label().as_deref(), Some("S3 ×2, S2 ×2"));
    // Pas de `skill` écrit pour Whirler : pas d'avertissement pour lui.
    assert!(w.low_hp.is_none());

    // Shamann : un coup sur Golem 2 ; le tour sur un allié ne fait aucun dégât. Son `skill`
    // est écrit : les tours l'emportent, et un avertissement le dit.
    let s = &config.targets[1].criteria.derived;
    assert_eq!(s.uses.len(), 1);
    assert_eq!((s.uses[0].skill.slot, s.uses[0].casts), (1, 1));
    assert_eq!(s.uses[0].foes[0].hp, 26235.0);
    assert_eq!(config.warnings.len(), 1, "{:?}", config.warnings);
    assert!(config.warnings[0].contains("Shamann"));
    // Les tours de l'équipe passent par le cache des skills et des donjons.
    let raw: config::CriteriaFile = toml::from_str(WHIRLER_TEAM).unwrap();
    assert!(raw.needs_skills() && raw.needs_dungeons());
}

#[test]
fn a_member_without_damage_turns_keeps_its_skill() {
    // Shamann n'a que S1 contre un allié : retour au skill écrit contre le boss.
    let text = WHIRLER_TEAM.replace("\"Shamann S1 -> Golem 2\",\n", "");
    let config = resolve_derived(&text).unwrap();
    let s = &config.targets[1].criteria.derived;
    assert_eq!(s.uses.len(), 1);
    assert_eq!(s.uses[0].foes[0].hp, 238620.0);
    assert!(config.warnings.is_empty(), "{:?}", config.warnings);
}

#[test]
fn low_hp_comes_from_the_monster_and_its_team() {
    let low = WHIRLER_TEAM.replace(
        "name = \"Whirler\"\npriority = 1\n",
        "name = \"Whirler\"\npriority = 1\nhp = \"low\"\n",
    );
    let config = resolve_derived(&low).unwrap();
    assert_eq!(config.targets[0].criteria.derived.low_hp, Some(30.0));
    assert_eq!(config.targets[1].criteria.derived.low_hp, None);
    let custom = low.replace("members =", "low_hp = 45.0\nmembers =");
    let config = resolve_derived(&custom).unwrap();
    assert_eq!(config.targets[0].criteria.derived.low_hp, Some(45.0));

    // Hors équipe : 30 aussi ; la formule S2 (2 − PV %) vaut 1,7 fois sa valeur à PV pleins.
    let alone = "[[monster]]
name = \"Whirler\"
priority = 1
skill = 2
hp = \"low\"
weights = { DMG = 1 }
";
    let full = alone.replace("hp = \"low\"\n", "");
    let (low, full) = (
        resolve_derived(alone).unwrap(),
        resolve_derived(&full).unwrap(),
    );
    assert_eq!(low.targets[0].criteria.derived.low_hp, Some(30.0));
    let dmg = |c: &Config| c.targets[0].criteria.derived.without[Derived::Dmg as usize];
    assert!(
        (dmg(&low) / dmg(&full) - 1.7).abs() < 1e-9,
        "{} {}",
        dmg(&low),
        dmg(&full)
    );
}

/// `artifact_weights` : un nom d'effet connu devient un poids par point (1 = un roll max), un nom
/// inconnu est refusé avec la liste des noms.
#[test]
fn artifact_weights_by_effect_name() {
    let toml = |name: &str| {
        format!(
            "[[monster]]\nname = \"Rica\"\
        \nweights = {{ SPD = 1 }}\npriority = 1\n[monster.artifact_weights]\n\"{name}\" = 2"
        )
    };
    let config = config::parse(&toml("Life Drain"), &account(), &bestiary()).unwrap();
    assert_eq!(config.targets[0].criteria.gear.named, [(215, 2.0 / 8.0)]);
    let err = config::parse(&toml("Vampirism"), &account(), &bestiary()).unwrap_err();
    assert!(
        err.contains("Vampirism") && err.contains("Life Drain"),
        "{err}"
    );
}

const TWO_TEAMS: &str = "[[monster]]
name = \"Rica\"
priority = 1
weights = { SPD = 1 }
[[monster]]
name = \"Pyro\"
priority = 2
weights = { SPD = 1 }
[[monster]]
name = \"Lushen\"
priority = 3
weights = { SPD = 1 }
[[team]]
name = \"a\"
content = \"arena\"
members = [\"Rica\", \"Pyro\"]
speed_tune = [\"Rica >= 170\", \"Pyro >= Rica + 3\"]
[[team]]
name = \"b\"
content = \"arena\"
members = [\"Rica\"]
";

/// `preset` vaut vrai par défaut, ne s'écrit que faux, et une cible naît par (équipe, monstre) :
/// Rica a deux cibles, Pyro une, Lushen (hors équipe) une sans équipe. Le speed tune de la
/// vitesse fixe de l'équipe a ne vaut que pour la copie de Rica dans a.
#[test]
fn one_target_per_team_of_a_monster() {
    let raw: config::CriteriaFile = toml::from_str(TWO_TEAMS).unwrap();
    assert!(raw.teams.iter().all(|t| t.preset));
    let config = config::resolve(&raw, &account(), &bestiary(), None, None).unwrap();
    assert!(config.teams.iter().all(|t| t.preset));
    let keys: Vec<_> = config
        .targets
        .iter()
        .map(|t| (t.name.as_str(), t.team))
        .collect();
    assert_eq!(
        keys,
        [
            ("Rica", Some(0)),
            ("Rica", Some(1)),
            ("Pyro", Some(0)),
            ("Lushen", None)
        ]
    );
    let min_spd = |i: usize| config.targets[i].criteria.min[Sheet::Spd];
    assert_eq!(min_spd(0), Some(170.0));
    assert_eq!(min_spd(1), None);
    assert_eq!(config.speed_tunes.len(), 1);
    assert_eq!(config.speed_tunes[0].team, 0);

    let mut raw = raw;
    raw.teams[1].preset = false;
    let text = toml::to_string(&raw).unwrap();
    assert_eq!(text.matches("preset = false").count(), 1, "{text}");
    assert_eq!(toml::from_str::<config::CriteriaFile>(&text).unwrap(), raw);
}

/// Seules deux équipes sans preset ne partagent pas un monstre.
#[test]
fn only_teams_without_preset_refuse_a_shared_monster() {
    let mut raw: config::CriteriaFile = toml::from_str(TWO_TEAMS).unwrap();
    let ok = |raw: &config::CriteriaFile| config::resolve(raw, &account(), &bestiary(), None, None);
    assert!(ok(&raw).is_ok());
    raw.teams[0].preset = false;
    assert!(ok(&raw).is_ok());
    raw.teams[1].preset = false;
    let err = ok(&raw).unwrap_err();
    assert!(err.contains("Rica already belongs to team a"), "{err}");
}

#[test]
fn time_limit_round_trips_and_is_omitted_when_absent() {
    let dir = std::env::temp_dir().join(format!("swrayon-limit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("criteria.toml");
    let file = config::CriteriaFile {
        time_limit: Some(10.0),
        ..Default::default()
    };
    config::write(&path, &file).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("time_limit = 10"), "{text}");
    assert_eq!(config::read(&path).unwrap().time_limit, Some(10.0));
    config::write(&path, &config::CriteriaFile::default()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!text.contains("time_limit"), "{text}");
}

/// Résout un `[[monster]]` de Rica, sans skill, avec `body` en plus.
fn rica(body: &str) -> Result<config::Config, String> {
    let toml = format!("[[monster]]\nname = \"Rica\"\npriority = 1\n{body}\n");
    config::parse(&toml, &account(), &bestiary())
}

#[test]
fn optimize_without_weight_is_refused() {
    let msg = "[[monster]] Rica: no weight (write at least one in `weights`)";
    assert_eq!(rica("").unwrap_err(), msg);
    assert_eq!(rica("weights = { SPD = 0 }").unwrap_err(), msg);
    assert!(rica("weights = { SPD = 1 }").is_ok());
    // `keep` et `neglect` n'en ont pas besoin, ni un phénotype `trash`.
    for body in [
        "rune_mode = \"keep\"",
        "rune_mode = \"neglect\"",
        "phenotype = \"trash\"",
    ] {
        assert!(rica(body).is_ok(), "{body}");
    }
    // Le focus n'existe plus : le champ est inconnu.
    assert!(rica("focus = \"SPD\"\nweights = { SPD = 1 }").is_err());
}

/// Shaina (Chakram Dancer Feu, 21912) donne +25 % de précision à elle-même et à la Boomerang
/// Warrior de son équipe (Sabrina, 22011) : leur `cap_acc` en demande 25 de moins sur la fiche.
/// Talia (Chakram Dancer Eau) n'en profite pas, ni Sabrina dans une équipe sans Shaina.
#[test]
fn shaina_passive_lowers_the_accuracy_cap() {
    let monster = |unit_id, master_id| Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element: 1,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        skills: Vec::new(),
    };
    let account = Account {
        monsters: vec![monster(1, 21912), monster(2, 22011), monster(3, 21911)],
        ..Default::default()
    };
    let entry = |com2us_id, name: &str| Entry {
        com2us_id,
        name: name.into(),
        element: "Water".into(),
        lead: None,
        image_filename: String::new(),
        archetype: String::new(),
    };
    let bestiary = Bestiary(vec![
        entry(21912, "Shaina"),
        entry(22011, "Sabrina"),
        entry(21911, "Talia"),
    ]);
    let mut toml = String::new();
    for (p, name) in ["Shaina", "Sabrina", "Talia"].iter().enumerate() {
        toml.push_str(&format!(
            "[[monster]]\nname = \"{name}\"\npriority = {}\ncap_acc = true\n\
             weights = {{ ATK = 1 }}\n\n",
            p + 1
        ));
    }
    toml.push_str(
        "[[team]]\nname = \"with\"\ncontent = \"dungeon\"\n\
         members = [\"Shaina\", \"Sabrina\", \"Talia\"]\ndungeon = \"Giant's Keep B12\"\n\n\
         [[team]]\nname = \"without\"\ncontent = \"dungeon\"\n\
         members = [\"Sabrina\"]\ndungeon = \"Giant's Keep B12\"\n",
    );
    let raw: config::CriteriaFile = toml::from_str(&toml).unwrap();
    let dungeons = Dungeons::load("tests/fixtures/mini_donjons.json").unwrap();
    let config = config::resolve(&raw, &account, &bestiary, None, Some(&dungeons)).unwrap();
    let cap = |unit_id: u64, team: usize| {
        let t = config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == unit_id && t.team == Some(team))
            .unwrap();
        (t.criteria.min[Sheet::Acc], t.criteria.derived.acc_passive)
    };
    // RES max 70 (Golems) : 55 sans passif, 30 avec.
    assert_eq!(cap(1, 0), (Some(30.0), 25.0));
    assert_eq!(cap(2, 0), (Some(30.0), 25.0));
    assert_eq!(cap(3, 0), (Some(55.0), 0.0));
    assert_eq!(cap(2, 1), (Some(55.0), 0.0));
}
