use swrayon::assign::{self, Assignment};
use swrayon::bestiary::{Bestiary, Entry, Lead};
use swrayon::config::{self, Config};
use swrayon::export::{Account, Effect, Monster, Rune, Stat, Sub};
use swrayon::search::SearchOutcome;
use swrayon::stats::{self, SPD};

fn monster(unit_id: u64, master_id: u32, element: u8, spd: f64) -> Monster {
    Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element,
        hp: 10000.0,
        atk: 800.0,
        def: 500.0,
        spd,
        crit_rate: 15.0,
        crit_dmg: 50.0,
        res: 15.0,
        acc: 0.0,
        artifact_hp: 0.0,
        artifact_atk: 0.0,
        artifact_def: 0.0,
    }
}

fn rune(id: u64, slot: u8, main: Stat, sub: Sub, owner: Option<u64>) -> Rune {
    let value = match main {
        Stat::Atk | Stat::Def => 160.0,
        Stat::Hp => 2448.0,
        Stat::Spd => 42.0,
        _ => 63.0,
    };
    Rune {
        id,
        slot,
        set_id: 15,
        stars: 6,
        upgrade: 15,
        main: Effect { stat: main, value },
        innate: None,
        subs: vec![sub],
        owner,
    }
}

fn sub(stat: Stat, value: f64) -> Sub {
    Sub {
        stat,
        value,
        gem: false,
        grind: 0.0,
    }
}

/// Par slot : deux runes rapides (SPD +15, ids 1x et 2x), une rune PV (3x) et une rune très
/// rapide de Veromos, exclu (4x). En slot 2, la rune 52 (SPD +25) est la meilleure disputée.
fn account() -> Account {
    use Stat::*;
    let mut runes = Vec::new();
    for slot in 1..=6u8 {
        let main = match slot {
            1 => Atk,
            2 => Spd,
            3 => Def,
            5 => Hp,
            _ => HpPct,
        };
        let s = slot as u64;
        runes.push(rune(10 + s, slot, main, sub(Spd, 15.0), None));
        runes.push(rune(20 + s, slot, main, sub(Spd, 15.0), None));
        let tank = if slot == 2 { HpPct } else { main };
        runes.push(rune(30 + s, slot, tank, sub(HpPct, 30.0), None));
        runes.push(rune(40 + s, slot, main, sub(Spd, 30.0), Some(4)));
    }
    runes.push(rune(52, 2, Spd, sub(Spd, 25.0), None));
    Account {
        monsters: vec![
            monster(1, 14105, 2, 100.0), // Rica, lead SPD 24 % Fire
            monster(2, 90001, 2, 115.0), // Pyro
            monster(3, 13413, 3, 103.0), // Lushen
            monster(4, 90002, 2, 100.0), // Veromos
            monster(5, 11014, 4, 105.0), // Belladeon
            monster(6, 11014, 4, 105.0), // Belladeon
        ],
        runes,
    }
}

fn bestiary() -> Bestiary {
    let entry = |id, name: &str, element: &str, lead| Entry {
        com2us_id: id,
        name: name.into(),
        element: element.into(),
        lead,
    };
    Bestiary(vec![
        entry(
            14105,
            "Rica",
            "Fire",
            Some(Lead {
                stat: "Attack Speed".into(),
                amount: 24.0,
                area: "Element".into(),
                element: Some("Fire".into()),
            }),
        ),
        entry(90001, "Pyro", "Fire", None),
        entry(
            13413,
            "Lushen",
            "Wind",
            Some(Lead {
                stat: "Attack Power".into(),
                amount: 33.0,
                area: "Dungeon".into(),
                element: None,
            }),
        ),
        entry(90002, "Veromos", "Fire", None),
        entry(11014, "Belladeon", "Light", None),
    ])
}

fn run() -> (Account, Config, Vec<Assignment>) {
    let account = account();
    let config = config::load("tests/fixtures/criteres.toml", &account, &bestiary()).unwrap();
    let result = assign::greedy(&account, &config);
    (account, config, result)
}

fn get(result: &[Assignment], unit_id: u64) -> &Assignment {
    result.iter().find(|a| a.unit_id == unit_id).unwrap()
}

fn speed(account: &Account, a: &Assignment, m: &Monster) -> f64 {
    let runes: Vec<&Rune> = a
        .runes
        .iter()
        .map(|id| account.runes.iter().find(|r| r.id == *id).unwrap())
        .collect();
    stats::fiche_stats(m, &runes)[SPD] + m.spd * 0.24
}

#[test]
fn priority_monster_gets_contested_rune() {
    let (_, _, result) = run();
    let names: Vec<&str> = result.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Rica", "Pyro", "Lushen"]);
    for a in &result {
        assert!(matches!(a.outcome, SearchOutcome::Found { .. }), "{a:?}");
    }
    assert!(get(&result, 1).runes.contains(&52));
    assert!(!get(&result, 3).runes.contains(&52));
}

#[test]
fn speed_tune_holds_on_combat_speed_with_lead() {
    let (account, config, result) = run();
    let (rica, pyro) = (get(&result, 1), get(&result, 2));
    assert_eq!(rica.criteria.lead_spd_pct, 24.0);
    assert_eq!(pyro.criteria.lead_spd_pct, 24.0);
    assert_eq!(get(&result, 3).criteria.lead_spd_pct, 0.0);

    let rica_speed = speed(&account, rica, &account.monsters[0]);
    let pyro_speed = speed(&account, pyro, &account.monsters[1]);
    assert_eq!(rica_speed, 266.0);
    assert_eq!(pyro.criteria.min[SPD], Some(269.0));
    assert!(
        pyro_speed >= rica_speed + 3.0,
        "{pyro_speed} < {rica_speed} + 3"
    );
    // Sans le speed tune, Pyro (poids PV) aurait pris les runes PV.
    assert!(
        pyro.runes.iter().all(|id| (11..=26).contains(id)),
        "{:?}",
        pyro.runes
    );

    let st = &config.teams[0].speed_tunes[0];
    assert_eq!((st.faster, st.slower, st.gap), (2, 1, 3.0));
}

#[test]
fn excluded_monster_keeps_its_runes() {
    let (_, config, result) = run();
    assert_eq!(config.excluded, [4]);
    for a in &result {
        assert!(!a.runes.iter().any(|id| (41..=46).contains(id)), "{a:?}");
    }
}

#[test]
fn duplicate_name_without_unit_id_is_an_error() {
    let toml = "mode = \"glouton\"\n[[monstre]]\nnom = \"Belladeon\"\npriorite = 1\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("précisez unit_id"), "{err}");
    assert!(err.contains("unit_id 5 : Light, niveau 40, 6★"), "{err}");
    assert!(err.contains("unit_id 6 :"), "{err}");

    let toml = format!("{toml}unit_id = 6\n");
    let config = config::parse(&toml, &account(), &bestiary()).unwrap();
    assert_eq!(config.targets[0].monster.unit_id, 6);
}

#[test]
fn team_member_must_be_declared() {
    let toml = "mode = \"glouton\"\n[[monstre]]\nnom = \"Rica\"\npriorite = 1\n\
                [[equipe]]\nnom = \"e\"\ncontenu = \"arene\"\nmembres = [\"Rica\", \"Pyro\"]\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(
        err.contains("Pyro n'est pas déclaré dans [[monstre]]"),
        "{err}"
    );
}

#[test]
fn speed_tune_caps_the_slower_monster_built_second() {
    // Rica (priorité 1) est runée d'abord : Pyro, plus lente, reçoit un max.
    let toml = r#"
mode = "glouton"
exclus = ["Veromos"]
[[monstre]]
nom = "Rica"
priorite = 1
slot2 = ["SPD"]
poids = { SPD = 1 }
[[monstre]]
nom = "Pyro"
priorite = 2
poids = { SPD = 1 }
[[equipe]]
nom = "arene"
contenu = "arene"
lead = "Rica"
membres = ["Rica", "Pyro"]
speed_tune = ["Rica >= Pyro + 3"]
"#;
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::greedy(&account, &config);
    let (rica, pyro) = (get(&result, 1), get(&result, 2));
    assert!(
        matches!(pyro.outcome, SearchOutcome::Found { .. }),
        "{pyro:?}"
    );
    let rica_speed = speed(&account, rica, &account.monsters[0]);
    let pyro_speed = speed(&account, pyro, &account.monsters[1]);
    assert_eq!(rica_speed, 266.0);
    assert_eq!(pyro.criteria.max[SPD], Some(rica_speed - 3.0));
    assert!(
        rica_speed >= pyro_speed + 3.0,
        "{rica_speed} < {pyro_speed} + 3"
    );
    // Sans le max, Pyro (poids SPD, 115 de base) aurait atteint 274,6.
    assert!(pyro_speed < 274.0, "{pyro_speed}");
}

#[test]
fn ticks_max_zero_is_an_error() {
    let toml = "mode = \"glouton\"\n[[monstre]]\nnom = \"Rica\"\npriorite = 1\nticks_max = 0\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("ticks_max doit valoir au moins 1"), "{err}");
}
