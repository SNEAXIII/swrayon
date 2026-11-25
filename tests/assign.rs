use swrayon::assign::{self, Assignment};
use swrayon::bestiary::{Bestiary, Entry, Lead};
use swrayon::config::{self, Config};
use swrayon::export::{Account, Effect, Monster, Rune, Stat, Sub};
use swrayon::search::{self, SearchOutcome};
use swrayon::stats::{self, Fiche};

fn monster(unit_id: u64, master_id: u32, element: u8, spd: f64) -> Monster {
    Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element,
        base: [10000.0, 800.0, 500.0, spd, 15.0, 50.0, 15.0, 0.0],
        artifact: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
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
    assign::combat_speed(m, &runes, &a.criteria)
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
    // Bonus du compte (15 % par défaut) plus le lead.
    assert_eq!(rica.criteria.spd_bonus_pct, 39.0);
    assert_eq!(pyro.criteria.spd_bonus_pct, 39.0);
    assert_eq!(get(&result, 3).criteria.spd_bonus_pct, 15.0);

    let rica_speed = speed(&account, rica, &account.monsters[0]);
    let pyro_speed = speed(&account, pyro, &account.monsters[1]);
    // 100 × 1,39 + 142 de runes.
    assert_eq!(rica_speed, 281.0);
    assert_eq!(pyro.criteria.min[Fiche::Spd], Some(284.0));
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

    let st = &config.speed_tunes[0];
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
    assert_eq!(rica_speed, 281.0);
    assert_eq!(pyro.criteria.max[Fiche::Spd], Some(rica_speed - 3.0));
    assert!(
        rica_speed >= pyro_speed + 3.0,
        "{rica_speed} < {pyro_speed} + 3"
    );
    // Sans le max, Pyro (poids SPD, 115 de base) aurait atteint ceil(291,85).
    assert!(pyro_speed < 291.0, "{pyro_speed}");
}

/// Pyro (115 de base, +17,25 de bonus du compte) ne veut que des PV ; chaque rune SPD lui coûte
/// 30 % de PV. 3 runes SPD donnent 177,25, soit 178 arrondi : sans l'arrondi, il faudrait la rune
/// SPD du slot 2 (189,25), qui coûte 93 %.
#[test]
fn fixed_speed_is_a_combat_speed_minimum() {
    let monster = "mode = \"glouton\"
exclus = [\"Veromos\"]
                   [[monstre]]
nom = \"Pyro\"
priorite = 1
poids = { HP = 1 }
";
    let team = "[[equipe]]
nom = \"e\"
contenu = \"arene\"
membres = [\"Pyro\"]
";
    let account = account();
    for toml in [
        format!(
            "{monster}speed_tune = [\"Pyro >= 178\"]
"
        ),
        format!(
            "{monster}{team}speed_tune = [\"Pyro >= 170 + 8\"]
"
        ),
    ] {
        let config = config::parse(&toml, &account, &bestiary()).unwrap();
        assert!(config.speed_tunes.is_empty());
        let result = assign::greedy(&account, &config);
        let pyro = get(&result, 2);
        assert_eq!(pyro.criteria.min[Fiche::Spd], Some(178.0), "{toml}");
        assert_eq!(speed(&account, pyro, &account.monsters[1]), 178.0, "{toml}");
        assert!(
            !pyro.runes.iter().any(|id| [12, 22, 52].contains(id)),
            "{pyro:?}"
        );
    }

    let toml = format!(
        "{monster}speed_tune = [\"Pyro >= Rica\"]
"
    );
    let err = config::parse(&toml, &account, &bestiary()).unwrap_err();
    assert!(err.contains("seule une vitesse fixe"), "{err}");
}

#[test]
fn team_reads_enemies_and_boosts() {
    let toml = std::fs::read_to_string("tests/fixtures/criteres.toml").unwrap()
        + "ennemis = [169, 90]
boosts = [\"Rica -> tous\", \"Pyro -> Rica\"]
";
    let config = config::parse(&toml, &account(), &bestiary()).unwrap();
    let team = &config.teams[0];
    assert_eq!(
        (team.name.as_str(), &team.members[..]),
        ("arene", &[1, 2][..])
    );
    assert_eq!(team.enemies, [169, 90]);
    let boosts: Vec<_> = team.boosts.iter().map(|b| (b.booster, b.target)).collect();
    assert_eq!(boosts, [(1, None), (2, Some(1))]);

    let bad = toml.replace("\"Pyro -> Rica\"", "\"Pyro -> Lushen\"");
    let err = config::parse(&bad, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("Lushen n'est pas membre de l'équipe"), "{err}");
}

#[test]
fn ticks_max_zero_is_an_error() {
    let toml = "mode = \"glouton\"\n[[monstre]]\nnom = \"Rica\"\npriorite = 1\nticks_max = 0\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("ticks_max doit valoir au moins 1"), "{err}");
}

/// Rica (priorité 1, PV et SPD, PV ≥ 18 500) et Pyro (priorité 2, PV, 6 Will). Par slot : une
/// rune PV (HP% 30, ids 1x) et une rune SPD (SPD 20, ids 2x), toutes Will ; plus une Violent
/// SPD 22 en slot 1 (31), que Pyro ne peut pas porter.
fn balance_case(mode: &str) -> (Account, Config) {
    use Stat::*;
    let mut runes = Vec::new();
    for s in 1..=6u8 {
        runes.push(rune(10 + s as u64, s, Atk, sub(HpPct, 30.0), None));
        runes.push(rune(20 + s as u64, s, Atk, sub(Spd, 20.0), None));
    }
    let mut violent = rune(31, 1, Atk, sub(Spd, 22.0), None);
    violent.set_id = 13;
    runes.push(violent);
    let account = Account {
        monsters: vec![monster(1, 14105, 2, 100.0), monster(2, 90001, 2, 115.0)],
        runes,
    };
    let toml = format!(
        r#"
mode = "{mode}"
[[monstre]]
nom = "Rica"
priorite = 1
min = {{ HP = 18500 }}
poids = {{ HP = 1, SPD = 1 }}
[[monstre]]
nom = "Pyro"
priorite = 2
sets = [["Will", "Will", "Will"]]
poids = {{ HP = 1 }}
"#
    );
    let config = config::parse(&toml, &account, &bestiary()).unwrap();
    (account, config)
}

fn runes_of<'a>(account: &'a Account, a: &Assignment) -> Vec<&'a Rune> {
    a.runes
        .iter()
        .map(|id| account.runes.iter().find(|r| r.id == *id).unwrap())
        .collect()
}

/// Scores relatifs, dans l'ordre de `result` (priorité), et Σ (N − rang + 1) × score relatif.
fn objective(account: &Account, config: &Config, result: &[Assignment]) -> (Vec<f64>, f64) {
    let pool = assign::pool(account, config);
    let rel: Vec<f64> = result
        .iter()
        .map(|a| {
            let t = config
                .targets
                .iter()
                .find(|t| t.monster.unit_id == a.unit_id)
                .unwrap();
            let SearchOutcome::Found { score: solo, .. } =
                search::best_build(&t.monster, &pool, &t.criteria)
            else {
                panic!("{a:?}")
            };
            stats::score(
                &t.monster,
                &search::fiche(&t.monster, &runes_of(account, a), &t.criteria),
                &t.criteria.weights,
            ) / solo
        })
        .collect();
    let n = rel.len();
    let obj = rel
        .iter()
        .enumerate()
        .map(|(i, r)| (n - i) as f64 * r)
        .sum();
    (rel, obj)
}

/// Chaque build trouvé respecte ses critères de base : `best_build` sur ses seules 6 runes le
/// retrouve, avec le même score.
fn assert_valid(account: &Account, config: &Config, result: &[Assignment]) {
    let mut seen = std::collections::HashSet::new();
    for a in result {
        assert!(
            a.runes.iter().all(|id| seen.insert(*id)),
            "rune en double : {a:?}"
        );
        let t = config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == a.unit_id)
            .unwrap();
        let SearchOutcome::Found { score, .. } = a.outcome else {
            continue;
        };
        let own = runes_of(account, a);
        match search::best_build(&t.monster, &own, &t.criteria) {
            SearchOutcome::Found { score: s, .. } => assert!((s - score).abs() < 1e-9, "{a:?}"),
            other => panic!("{} hors critères : {other:?}", a.name),
        }
    }
}

#[test]
fn balance_raises_second_monster_without_breaking_criteria() {
    let (account, config) = balance_case("equilibre");
    let greedy = assign::greedy(&account, &config);
    let (rel, before) = objective(&account, &config, &greedy);
    assert_eq!(rel[0], 1.0);
    assert!(rel[1] < 0.01, "{rel:?}");

    let balanced = assign::run(&account, &config);
    assert_valid(&account, &config, &balanced);
    let (rel, after) = objective(&account, &config, &balanced);
    assert!(after > before + 0.3, "{before} → {after}");
    assert!(rel[1] >= 0.5, "{rel:?}");
    // Rica garde juste assez de runes PV pour son minimum, et prend la Violent libre.
    let rica = get(&balanced, 1);
    assert!(
        stats::fiche_stats(&account.monsters[0], &runes_of(&account, rica), None)[Fiche::Hp]
            >= 18500.0
    );
    assert!(rica.runes.contains(&31), "{rica:?}");
}

#[test]
fn glouton_mode_leaves_greedy_unchanged() {
    let (account, config) = balance_case("glouton");
    let greedy = assign::greedy(&account, &config);
    let result = assign::run(&account, &config);
    assert_eq!(result.len(), greedy.len());
    for (a, b) in result.iter().zip(&greedy) {
        assert_eq!(
            (a.unit_id, &a.runes, &a.outcome),
            (b.unit_id, &b.runes, &b.outcome)
        );
    }
    assert!(
        get(&result, 2)
            .runes
            .iter()
            .all(|id| (21..=26).contains(id))
    );
}

#[test]
fn balance_keeps_speed_tunes() {
    let account = account();
    let toml = std::fs::read_to_string("tests/fixtures/criteres.toml")
        .unwrap()
        .replace("\"glouton\"", "\"equilibre\"");
    let config = config::parse(&toml, &account, &bestiary()).unwrap();
    let result = assign::run(&account, &config);
    assert_valid(&account, &config, &result);
    let rica_speed = speed(&account, get(&result, 1), &account.monsters[0]);
    let pyro_speed = speed(&account, get(&result, 2), &account.monsters[1]);
    assert!(
        pyro_speed >= rica_speed + 3.0,
        "{pyro_speed} < {rica_speed} + 3"
    );
}

#[test]
fn speed_tune_without_gap_follows_position() {
    // Rica est à gauche de Pyro : à vitesse égale, Rica joue d'abord.
    let toml = std::fs::read_to_string("tests/fixtures/criteres.toml")
        .unwrap()
        .replace(
            "speed_tune = [\"Pyro >= Rica + 3\"]",
            "speed_tune = [\"Rica >= Pyro\", \"Pyro >= Rica\", \"Pyro >= Rica + 0\"]",
        );
    let config = config::parse(&toml, &account(), &bestiary()).unwrap();
    let tunes: Vec<_> = config
        .speed_tunes
        .iter()
        .map(|st| (st.faster, st.slower, st.gap))
        .collect();
    assert_eq!(tunes, [(1, 2, 0.0), (2, 1, 1.0), (2, 1, 0.0)]);
}

#[test]
fn current_runes_without_search() {
    let toml = "mode = \"glouton\"
[[monstre]]
nom = \"Veromos\"
priorite = 1
poids = { SPD = 1 }
[[monstre]]
nom = \"Rica\"
priorite = 2
";
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::current(&account, &config);
    let veromos = get(&result, 4);
    assert_eq!(veromos.runes, [41, 42, 43, 44, 45, 46]);
    assert!(
        matches!(veromos.outcome, SearchOutcome::Found { runes, .. } if runes == [41, 42, 43, 44, 45, 46])
    );
    assert_eq!(
        get(&result, 1).outcome,
        SearchOutcome::NoBuild {
            reason: "0 runes en place sur 6".into()
        }
    );

    let r = swrayon::report::build(&account, &bestiary(), &config.teams, &result);
    assert_eq!(r.removal_cost, 0);
    assert!(r.donors.is_empty());
    assert!(
        r.monsters[0]
            .runes
            .iter()
            .all(|r| r.origin == "déjà en place")
    );
}

#[test]
fn intangible_is_not_a_requested_set() {
    let toml = "mode = \"glouton\"\n[[monstre]]\nnom = \"Rica\"\npriorite = 1\nsets = [[\"Intangible\"]]\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("Intangible ne se demande pas"), "{err}");
}
