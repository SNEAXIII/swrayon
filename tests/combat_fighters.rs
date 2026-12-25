use swrayon::assign;
use swrayon::bestiary::{Bestiary, Lead};
use swrayon::combat::fighters;
use swrayon::config::{self, Config, CriteriaFile};
use swrayon::export::{self, Account};
use swrayon::gear::{RelicFamily, RelicStat};
use swrayon::report;
use swrayon::skills::Skills;
use swrayon::stats::{self, Sheet};

fn load() -> (Account, Bestiary, Skills, CriteriaFile) {
    let account = export::load("tests/fixtures/mini_export.json").unwrap();
    let bestiary = Bestiary::load("tests/fixtures/mini_bestiary.json").unwrap();
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let toml = "[[monster]]
name = \"Rica\"
weights = { SPD = 1 }
priority = 1
[[monster]]
name = \"Lushen\"
weights = { SPD = 1 }
priority = 2
[[team]]
name = \"arena\"
content = \"arena\"
lead = \"Rica\"
members = [\"Rica\", \"Lushen\"]
";
    let raw = toml::from_str(toml).unwrap();
    (account, bestiary, skills, raw)
}

fn resolved(raw: &CriteriaFile, account: &Account, bestiary: &Bestiary, skills: &Skills) -> Config {
    config::resolve(raw, account, bestiary, Some(skills), None).unwrap()
}

#[test]
fn fighters_match_derived_criteria_and_combat_speed() {
    let (account, bestiary, skills, raw) = load();
    let config = resolved(&raw, &account, &bestiary, &skills);
    let team = &raw.teams[0];
    let allies = fighters(&config, team, &account, &bestiary, &skills, None).unwrap();
    assert_eq!(allies.len(), 2);
    assert_eq!(allies[0].name, "Rica");
    assert_eq!(allies[1].position, 1);
    for (f, id) in allies.iter().zip(&config.teams[0].members) {
        let t = config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == *id)
            .unwrap();
        let worn: Vec<_> = account
            .runes
            .iter()
            .filter(|r| r.owner == Some(*id))
            .collect();
        let d = &t.criteria.derived;
        let sheet = d
            .gear
            .apply(stats::sheet_with_intangible(&t.monster, &worn));
        let speed = assign::combat_speed(&t.monster, &worn, &t.criteria);
        assert!(
            d.combat_pct[0] > 0.0,
            "the fixture must have a combat bonus"
        );
        // Source indépendante : l'EHP de combat de `DerivedCriteria` (PV et DEF de combat).
        let ehp = d.values(&t.monster, &sheet, speed)[1];
        let mine = f64::from(f.max_hp) * (1142.0 + 3.572 * f64::from(f.def)) / 1000.0;
        assert!((ehp - mine).abs() / ehp < 1e-3, "{ehp} vs {mine}");
        assert_eq!(f64::from(f.speed), speed);
        // Valeurs de la fixture, écrites en dur (runes, tours, guilde et lead compris).
        let expected = match f.name.as_str() {
            // Rica porte l'artefact 5001 (PV +1 500) et la relique 7001 (ATK +7 % de la base, 800).
            "Rica" => (18_798, 1_888, 785, 255, 159.0),
            _ => (7_500, 876, 875, 114, 75.0),
        };
        assert_eq!(
            (f.max_hp, f.atk, f.def, f.speed, f.crit_dmg),
            expected,
            "{}",
            f.name
        );
        assert_eq!(f.crit_dmg, sheet[Sheet::Cd] + d.cd_points);
        assert!(f.hp == f.max_hp && f.max_hp > 0);
    }
    // Les skills de l'export présents dans le cache, au niveau de l'export.
    assert!(
        allies[0]
            .skills
            .iter()
            .any(|(s, level)| s.com2us_id == 5515 && *level == 4)
    );
}

#[test]
fn build_stats_come_from_the_report_and_lead_gives_cr() {
    let (account, mut bestiary, skills, mut raw) = load();
    // Rica seule : Lushen n'a pas de runes, donc pas de build.
    raw.monsters.truncate(1);
    raw.teams[0].members = vec!["Rica".into()];
    let rica = bestiary.0.iter_mut().find(|e| e.name == "Rica").unwrap();
    rica.lead = Some(Lead {
        stat: "Critical Rate".into(),
        amount: 20.0,
        area: "Arena".into(),
        element: None,
    });
    let config = resolved(&raw, &account, &bestiary, &skills);
    let team = &raw.teams[0];
    let before = fighters(&config, team, &account, &bestiary, &skills, None).unwrap();
    // Le rapport des runes en place donne les mêmes combattants.
    let builds = assign::equipped_builds(&account, &config);
    let report = report::build(&account, &bestiary, &config.teams, &builds);
    let after = fighters(&config, team, &account, &bestiary, &skills, Some(&report)).unwrap();
    for (a, b) in before.iter().zip(&after) {
        assert_eq!(
            (a.max_hp, a.atk, a.def, a.speed),
            (b.max_hp, b.atk, b.def, b.speed)
        );
        assert_eq!(a.crit_rate, b.crit_rate);
    }
    let worn: Vec<_> = account
        .runes
        .iter()
        .filter(|r| r.owner == Some(1001))
        .collect();
    let sheet = stats::sheet_with_intangible(
        &config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == 1001)
            .unwrap()
            .monster,
        &worn,
    );
    assert_eq!(before[0].crit_rate, sheet[Sheet::Cr] + 20.0);
}

#[test]
fn a_team_missing_from_the_report_is_an_error() {
    let (account, bestiary, skills, raw) = load();
    let config = resolved(&raw, &account, &bestiary, &skills);
    let report = report::build(&account, &bestiary, &[], &[]);
    let err = fighters(
        &config,
        &raw.teams[0],
        &account,
        &bestiary,
        &skills,
        Some(&report),
    );
    assert!(err.unwrap_err().contains("not in the report"));
}

#[test]
fn a_member_without_a_build_is_an_error() {
    let (account, bestiary, skills, raw) = load();
    let config = resolved(&raw, &account, &bestiary, &skills);
    let builds = assign::equipped_builds(&account, &config);
    let report = report::build(&account, &bestiary, &config.teams, &builds);
    let err = fighters(
        &config,
        &raw.teams[0],
        &account,
        &bestiary,
        &skills,
        Some(&report),
    );
    let message = err.unwrap_err();
    assert!(message.contains("Lushen has no build"), "{message}");
}

#[test]
fn duplicate_enemy_names_are_numbered_left_to_right() {
    let labels = swrayon::combat::enemy_labels(["Golem", "Kuhn", "Golem", "Crystal"]);
    assert_eq!(labels, ["Golem 1", "Kuhn", "Golem 2", "Crystal"]);
}

/// Avec un rapport, la propriété de la relique du build compte, comme celle en place sans
/// rapport ; sans relique au rapport, l'ATK de combat baisse.
#[test]
fn the_relic_of_the_report_counts() {
    let (mut account, bestiary, skills, mut raw) = load();
    raw.monsters.truncate(1);
    raw.teams[0].members = vec!["Rica".into()];
    let relic = account.relics.iter_mut().find(|r| r.id == 7001).unwrap();
    // ATK +1 % de la base par tranche de 10 de vitesse de combat.
    (relic.family, relic.stat, relic.threshold, relic.bonus) =
        (RelicFamily::Valiant, RelicStat::Spd, 10.0, 1.0);
    let config = resolved(&raw, &account, &bestiary, &skills);
    let team = &raw.teams[0];
    let before = fighters(&config, team, &account, &bestiary, &skills, None).unwrap();
    let builds = assign::equipped_builds(&account, &config);
    let mut report = report::build(&account, &bestiary, &config.teams, &builds);
    let after = fighters(&config, team, &account, &bestiary, &skills, Some(&report)).unwrap();
    assert_eq!(before[0].atk, after[0].atk);
    report.monsters[0].relic = None;
    let bare = fighters(&config, team, &account, &bestiary, &skills, Some(&report)).unwrap();
    assert!(
        bare[0].atk < after[0].atk,
        "{} vs {}",
        bare[0].atk,
        after[0].atk
    );
}

/// L'équipement porté (artefact 224, relique Conquest) arrive dans `Fighter::gear`, depuis
/// l'export comme depuis le rapport.
#[test]
fn the_gear_of_the_build_reaches_the_fighter() {
    let (mut account, bestiary, skills, mut raw) = load();
    raw.monsters.truncate(1);
    raw.teams[0].members = vec!["Rica".into()];
    let relic = account.relics.iter_mut().find(|r| r.id == 7001).unwrap();
    (relic.family, relic.stat, relic.threshold, relic.bonus) =
        (RelicFamily::Conquest, RelicStat::Spd, 10.0, 1.0);
    let config = resolved(&raw, &account, &bestiary, &skills);
    let team = &raw.teams[0];
    let worn = fighters(&config, team, &account, &bestiary, &skills, None).unwrap();
    assert_eq!(worn[0].gear.mods.single_cd, 14.0);
    assert!(worn[0].gear.relic.dmg_pct > 0.0);
    let builds = assign::equipped_builds(&account, &config);
    let mut report = report::build(&account, &bestiary, &config.teams, &builds);
    let built = fighters(&config, team, &account, &bestiary, &skills, Some(&report)).unwrap();
    assert_eq!(built[0].gear, worn[0].gear);
    // Sans artefact ni relique au rapport, le combattant n'a plus rien.
    report.monsters[0].artifacts.clear();
    report.monsters[0].relic = None;
    let bare = fighters(&config, team, &account, &bestiary, &skills, Some(&report)).unwrap();
    assert_eq!(bare[0].gear, Default::default());
}

/// Un set Fight imposé par les critères mais pas porté (Rica porte 6 Violent) : la config le
/// compte (+8 % d'ATK de base à l'équipe), le simulateur non, sur les runes en place.
#[test]
fn imposed_team_sets_not_worn_do_not_count_in_the_fight() {
    let (account, bestiary, skills, raw) = load();
    let mut fight = raw.clone();
    fight.monsters[0].sets = vec![vec!["Fight".into()]];
    let plain = resolved(&raw, &account, &bestiary, &skills);
    let imposed = resolved(&fight, &account, &bestiary, &skills);
    let pct = |c: &Config| c.targets[1].criteria.derived.combat_pct[1];
    assert_eq!(pct(&imposed), pct(&plain) + config::TEAM_SET_PCT);
    let team = &raw.teams[0];
    let atk = |c: &Config| {
        fighters(c, team, &account, &bestiary, &skills, None)
            .unwrap()
            .iter()
            .map(|f| f.atk)
            .collect::<Vec<_>>()
    };
    assert_eq!(atk(&imposed), atk(&plain));
}
