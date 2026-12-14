use swrayon::combat::{self, Condition, PriorityTarget, Target};
use swrayon::config::{self, CriteriaFile};
use swrayon::dungeons::Dungeons;

const TOML: &str = r#"
[[team]]
name = "GB12"
content = "dungeon"
dungeon = "Giant's Keep B12"
members = ["Prilea", "Teshar", "Teon", "Luna"]
tank = "Luna"
script.Prilea = ["S3 if !def_break", "S2 -> Kuhn", "S1"]

[[team.wave]]
wave = 2
turns = ["Prilea S3 -> Kuhn", "Teshar -> Kuhn", "Teon S2 -> Teshar", "Teshar S1 -> Golem 2"]

[[team.wave]]
wave = 4
one_shot = false
turns = ["Luna S1 -> Ancient Giant"]
"#;

fn floor() -> swrayon::dungeons::Floor {
    let d = Dungeons::load("tests/fixtures/mini_donjons.json").unwrap();
    d.floor("Giant's Keep B12").unwrap().clone()
}

fn parse(text: &str) -> config::TeamEntry {
    let file: CriteriaFile = toml::from_str(text).unwrap();
    file.teams[0].clone()
}

#[test]
fn reads_the_sheet_example_against_gb12() {
    let entry = parse(TOML);
    let plan = combat::plan(&entry, Some(&floor()), &entry.members).unwrap();
    assert_eq!(plan.tank, Some(3));
    assert_eq!(plan.waves.len(), 4);
    let p = &plan.priorities[0];
    assert_eq!(
        (p[0].slot, p[0].condition),
        (3, Some(Condition::NoDefBreak))
    );
    assert_eq!(
        p[1].target,
        Some(PriorityTarget::Enemy {
            name: "Kuhn".into(),
            number: None
        })
    );
    // Vague 2 : objectif Kuhn (indice 1), `Golem 2` est le second Golem.
    let w2 = &plan.waves[1];
    assert_eq!(w2.objective, vec![1]);
    assert!(w2.one_shot);
    let turns = w2.sequence.as_ref().unwrap();
    assert_eq!(turns[0].slot, Some(3));
    assert_eq!(turns[0].target, Target::Enemy(1));
    assert_eq!(turns[1].slot, None);
    assert_eq!(turns[2].target, Target::Ally(1));
    assert_eq!(turns[3].target, Target::Enemy(2));
    // Vague sans séquence : `None`, tous les ennemis à tuer.
    assert!(plan.waves[0].sequence.is_none());
    assert_eq!(plan.waves[0].objective, vec![0, 1, 2, 3]);
    // Dernière vague : le boss.
    assert_eq!(plan.waves[3].objective, vec![0]);
    assert!(!plan.waves[3].one_shot);
}

#[test]
fn refuses_bad_entries_with_a_clear_message() {
    let cases = [
        ("Teshar S1 -> Golem", "ambiguous"),
        ("Teshar S1 -> Golem 3", "unknown target"),
        ("Teshar S1 -> Nobody", "unknown target"),
        ("Nobody S1 -> Kuhn", "not in the team"),
        ("Teshar S5 -> Kuhn", "S5"),
        ("Teshar S1", "needs a target"),
    ];
    for (turn, expected) in cases {
        let mut entry = parse(TOML);
        entry.wave[0].turns = vec![turn.to_string()];
        let err = combat::plan(&entry, Some(&floor()), &entry.members).unwrap_err();
        assert!(err.contains("\"GB12\"") && err.contains("wave 2"), "{err}");
        assert!(err.contains(turn) && err.contains(expected), "{err}");
    }
    let mut entry = parse(TOML);
    entry.wave[0].wave = 9;
    let err = combat::plan(&entry, Some(&floor()), &entry.members).unwrap_err();
    assert!(err.contains("wave 9"), "{err}");
    let mut entry = parse(TOML);
    entry.tank = Some("Nobody".into());
    assert!(combat::plan(&entry, Some(&floor()), &entry.members).is_err());
    let mut entry = parse(TOML);
    entry.script.insert("Nobody".into(), vec!["S1".into()]);
    assert!(combat::plan(&entry, Some(&floor()), &entry.members).is_err());
}

#[test]
fn toml_without_the_new_fields_round_trips() {
    let text = r#"
[[team]]
name = "GB12"
content = "dungeon"
members = ["Prilea"]
"#;
    let file: CriteriaFile = toml::from_str(text).unwrap();
    let written = toml::to_string(&file).unwrap();
    assert!(!written.contains("tank") && !written.contains("script") && !written.contains("wave"));
    let again: CriteriaFile = toml::from_str(&written).unwrap();
    assert_eq!(file.teams, again.teams);
    // Avec les nouveaux champs aussi.
    let file: CriteriaFile = toml::from_str(TOML).unwrap();
    let again: CriteriaFile = toml::from_str(&toml::to_string(&file).unwrap()).unwrap();
    assert_eq!(file.teams, again.teams);
}

#[test]
fn formatting_round_trips_with_the_parser() {
    let entry = parse(TOML);
    let floor = floor();
    let members = &entry.members;
    let plan = combat::plan(&entry, Some(&floor), members).unwrap();

    // Les tours de la vague 2 reviennent à l'identique, `Golem 2` compris.
    let enemies = &floor.waves[1];
    let turns = plan.waves[1].sequence.as_ref().unwrap();
    let written: Vec<String> = turns
        .iter()
        .map(|t| combat::format_turn(t, members, enemies))
        .collect();
    assert_eq!(written, entry.wave[0].turns);
    let written = combat::format_turn(&turns[3], members, enemies);
    assert_eq!(written, "Teshar S1 -> Golem 2");

    // Les priorités aussi, avec leur condition.
    let list: Vec<String> = plan.priorities[0]
        .iter()
        .map(|p| combat::format_priority(p, members))
        .collect();
    assert_eq!(list, entry.script["Prilea"]);

    // Aller-retour complet : un TOML réécrit à partir du plan donne le même plan.
    let mut again = entry.clone();
    again.script.insert("Prilea".into(), list);
    again.wave[0].turns = turns
        .iter()
        .map(|t| combat::format_turn(t, members, enemies))
        .collect();
    let plan2 = combat::plan(&again, Some(&floor), members).unwrap();
    assert_eq!(plan2, plan);

    // Cas que le TOML de la fiche n'a pas : cible alliée, cible numérotée, `def_break`.
    for text in [
        "S3 -> Teshar if !def_break",
        "S1 -> Golem 2 if def_break",
        "S2 -> Kuhn",
    ] {
        let p = combat::plan(
            &config::TeamEntry {
                script: [("Prilea".to_string(), vec![text.to_string()])].into(),
                ..entry.clone()
            },
            Some(&floor),
            members,
        )
        .unwrap();
        assert_eq!(combat::format_priority(&p.priorities[0][0], members), text);
    }
}

#[test]
fn single_entries_parse_like_the_plan() {
    let entry = parse(TOML);
    let floor = floor();
    let members = &entry.members;
    let turn = combat::parse_turn_entry("Teshar S1 -> Golem 2", members, &floor.waves[1]).unwrap();
    assert_eq!(
        (turn.actor, turn.slot, turn.target),
        (1, Some(1), Target::Enemy(2))
    );
    let err = combat::parse_turn_entry("Teshar S1 -> Nobody", members, &floor.waves[1]);
    assert!(err.unwrap_err().contains("unknown target"));

    let p = combat::parse_priority_entry("S2 -> Kuhn if def_break", members, Some(&floor)).unwrap();
    assert_eq!((p.slot, p.condition), (2, Some(Condition::DefBreak)));
    let err = combat::parse_priority_entry("S2 -> Nobody", members, Some(&floor));
    assert!(err.unwrap_err().contains("unknown target"));
    // Sans étage, une cible ennemie n'est pas vérifiée.
    assert!(combat::parse_priority_entry("S2 -> Nobody", members, None).is_ok());
}

#[test]
fn edited_entries_survive_write_and_read() {
    let mut file: CriteriaFile = toml::from_str(TOML).unwrap();
    let floor = floor();
    // Ce que l'éditeur de la GUI écrit : tank, liste de priorités, séquence ajoutée.
    let entry = &mut file.teams[0];
    entry.tank = Some("Teon".into());
    entry
        .script
        .insert("Teshar".into(), vec!["S1 -> Golem 2".into()]);
    entry.wave.insert(
        0,
        config::WaveEntry {
            wave: 1,
            one_shot: false,
            before_enemies: true,
            turns: vec!["Teshar -> Golem 1".into()],
        },
    );
    let path = std::env::temp_dir().join(format!("swrayon-edit-{}.toml", std::process::id()));
    config::write(&path, &file).unwrap();
    let back = config::read(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(back, file);
    let (a, b) = (&file.teams[0], &back.teams[0]);
    let plan_a = combat::plan(a, Some(&floor), &a.members).unwrap();
    let plan_b = combat::plan(b, Some(&floor), &b.members).unwrap();
    assert_eq!(plan_a, plan_b);
    assert!(!plan_b.waves[0].one_shot);
}

#[test]
fn the_hp_selector_is_read_and_written() {
    use swrayon::config::HpState;
    let entry = parse(TOML);
    let floor = floor();
    let members = &entry.members;
    let enemies = &floor.waves[1];
    for (text, hp, target) in [
        (
            "Teshar S2 -> Kuhn low",
            Some(HpState::Low),
            Target::Enemy(1),
        ),
        (
            "Teshar S2 -> Kuhn full",
            Some(HpState::Full),
            Target::Enemy(1),
        ),
        (
            "Teshar -> Golem 2 low",
            Some(HpState::Low),
            Target::Enemy(2),
        ),
        (
            "Teshar S1 -> Luna full",
            Some(HpState::Full),
            Target::Ally(3),
        ),
        ("Teshar S2 -> Kuhn", None, Target::Enemy(1)),
    ] {
        let turn = combat::parse_turn_entry(text, members, enemies).unwrap();
        assert_eq!((turn.hp, turn.target), (hp, target), "{text}");
        assert_eq!(combat::format_turn(&turn, members, enemies), text);
    }
}

#[test]
fn the_plan_carries_the_team_low_hp() {
    let mut entry = parse(TOML);
    let floor = floor();
    let plan = combat::plan(&entry, Some(&floor), &entry.members).unwrap();
    assert_eq!(plan.low_hp, 30.0);
    entry.low_hp = Some(45.0);
    let plan = combat::plan(&entry, Some(&floor), &entry.members).unwrap();
    assert_eq!(plan.low_hp, 45.0);
    entry.wave[0].turns = vec!["Teshar S1 -> Kuhn low".into()];
    let plan = combat::plan(&entry, Some(&floor), &entry.members).unwrap();
    let turns = plan.waves[1].sequence.as_ref().unwrap();
    assert_eq!(turns[0].hp, Some(config::HpState::Low));
}

/// ` no_kill` se lit avec ou sans sélecteur de PV, dans les deux ordres, et s'écrit après lui.
#[test]
fn the_no_kill_suffix_is_read_and_written() {
    use swrayon::config::HpState;
    let entry = parse(TOML);
    let floor = floor();
    let members = &entry.members;
    let enemies = &floor.waves[1];
    for (text, written, hp, no_kill) in [
        ("Prilea S1 -> Golem 1 no_kill", None, None, true),
        (
            "Teshar S2 -> Kuhn low no_kill",
            None,
            Some(HpState::Low),
            true,
        ),
        (
            "Teshar S2 -> Kuhn no_kill full",
            Some("Teshar S2 -> Kuhn full no_kill"),
            Some(HpState::Full),
            true,
        ),
        ("Teshar S2 -> Kuhn low", None, Some(HpState::Low), false),
    ] {
        let turn = combat::parse_turn_entry(text, members, enemies).unwrap();
        assert_eq!((turn.hp, turn.no_kill), (hp, no_kill), "{text}");
        let out = combat::format_turn(&turn, members, enemies);
        assert_eq!(out, written.unwrap_or(text));
        assert_eq!(
            combat::parse_turn_entry(&out, members, enemies).unwrap(),
            turn
        );
    }
    // Un suffixe en double n'en est plus un : il reste dans le nom de la cible.
    assert!(
        combat::parse_turn_entry("Prilea S1 -> Kuhn no_kill no_kill", members, enemies).is_err()
    );
}

/// ` with A, B` choisit les alliés d'une attaque groupée ; il se place avant les suffixes de PV
/// et ` no_kill`, et refuse le lanceur, un doublon ou un nom hors de l'équipe.
#[test]
fn the_with_suffix_is_read_and_written() {
    let entry = parse(TOML);
    let floor = floor();
    let members = &entry.members;
    let enemies = &floor.waves[1];
    let turn = combat::parse_turn_entry(
        "Teon S2 -> Kuhn with Luna, Prilea low no_kill",
        members,
        enemies,
    )
    .unwrap();
    assert_eq!(turn.with, Some(vec![3, 0]));
    assert_eq!(turn.target, Target::Enemy(1));
    assert!(turn.no_kill);
    let out = combat::format_turn(&turn, members, enemies);
    assert_eq!(out, "Teon S2 -> Kuhn with Luna, Prilea low no_kill");
    assert_eq!(
        combat::parse_turn_entry(&out, members, enemies).unwrap(),
        turn
    );
    // Sans with : None, et rien d'écrit.
    let plain = combat::parse_turn_entry("Teon S2 -> Kuhn", members, enemies).unwrap();
    assert_eq!(plain.with, None);
    for bad in [
        "Teon S2 -> Kuhn with Teon",
        "Teon S2 -> Kuhn with Luna, Luna",
        "Teon S2 -> Kuhn with Nobody",
    ] {
        assert!(
            combat::parse_turn_entry(bad, members, enemies).is_err(),
            "{bad}"
        );
    }
}
