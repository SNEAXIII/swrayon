use swrayon::assign::{self, Assignment};
use swrayon::bestiary::{Bestiary, Entry, Lead};
use swrayon::combat::{self, Member};
use swrayon::config::{self, Config, CriteriaFile};
use swrayon::dungeons::{Dungeons, Enemy, Floor};
use swrayon::export::{Account, Effect, Monster, Rune, Stat, Sub};
use swrayon::gear::{Artifact, Relic, RelicFamily, RelicStat};
use swrayon::report;
use swrayon::search::{self, Build, GearPool, SearchOutcome};
use swrayon::skills::Skills;
use swrayon::stats::{self, Sheet};

fn monster(unit_id: u64, master_id: u32, element: u8, spd: f64) -> Monster {
    Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element,
        base: [10000.0, 800.0, 500.0, spd, 15.0, 50.0, 15.0, 0.0],
        skills: Vec::new(),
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
        ancient: false,
        locked: false,
        rarity: 5,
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
        ..Default::default()
    }
}

fn bestiary() -> Bestiary {
    let entry = |id, name: &str, element: &str, lead| Entry {
        com2us_id: id,
        name: name.into(),
        element: element.into(),
        lead,
        image_filename: String::new(),
        archetype: String::new(),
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
    let toml = std::fs::read_to_string("tests/fixtures/criteria.toml").unwrap();
    let config = config::parse(&toml, &account, &bestiary()).unwrap();
    let result = assign::solve_priority(&account, &config, None);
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
    assert_eq!(pyro.criteria.min[Sheet::Spd], Some(284.0));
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
    let toml =
        "mode = \"priority\"\n[[monster]]\nname = \"Belladeon\"\nfocus = \"SPD\"\npriority = 1\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("set unit_id"), "{err}");
    assert!(err.contains("unit_id 5: Light, level 40, 6★"), "{err}");
    assert!(err.contains("unit_id 6:"), "{err}");

    let toml = format!("{toml}unit_id = 6\n");
    let config = config::parse(&toml, &account(), &bestiary()).unwrap();
    assert_eq!(config.targets[0].monster.unit_id, 6);
}

#[test]
fn team_member_must_be_declared() {
    let toml = "mode = \"priority\"\n[[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\npriority = 1\n\
                [[team]]\nname = \"e\"\ncontent = \"arena\"\nmembers = [\"Rica\", \"Pyro\"]\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("Pyro is not declared in [[monster]]"), "{err}");
}

#[test]
fn speed_tune_caps_the_slower_monster_built_second() {
    // Rica (priorité 1) est runée d'abord : Pyro, plus lente, reçoit un max.
    let toml = r#"
mode = "priority"
excluded = ["Veromos"]
[[monster]]
name = "Rica"
focus = "SPD"
priority = 1
slot2 = ["SPD"]
weights = { SPD = 1 }
[[monster]]
name = "Pyro"
focus = "SPD"
priority = 2
weights = { SPD = 1 }
[[team]]
name = "arena"
content = "arena"
lead = "Rica"
members = ["Rica", "Pyro"]
speed_tune = ["Rica >= Pyro + 3"]
"#;
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::solve_priority(&account, &config, None);
    let (rica, pyro) = (get(&result, 1), get(&result, 2));
    assert!(
        matches!(pyro.outcome, SearchOutcome::Found { .. }),
        "{pyro:?}"
    );
    let rica_speed = speed(&account, rica, &account.monsters[0]);
    let pyro_speed = speed(&account, pyro, &account.monsters[1]);
    assert_eq!(rica_speed, 281.0);
    assert_eq!(pyro.criteria.max[Sheet::Spd], Some(rica_speed - 3.0));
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
    let monster = "mode = \"priority\"
excluded = [\"Veromos\"]
                   [[monster]]
name = \"Pyro\"
focus = \"SPD\"
priority = 1
weights = { HP = 1, SPD = 0 }
";
    let team = "[[team]]
name = \"e\"
content = \"arena\"
members = [\"Pyro\"]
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
        let result = assign::solve_priority(&account, &config, None);
        let pyro = get(&result, 2);
        assert_eq!(pyro.criteria.min[Sheet::Spd], Some(178.0), "{toml}");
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
    assert!(err.contains("only a fixed speed"), "{err}");
}

#[test]
fn team_reads_enemies_and_boosts() {
    let toml = std::fs::read_to_string("tests/fixtures/criteria.toml").unwrap()
        + "enemies = [169, 90]
boosts = [\"Rica -> all\", \"Pyro -> Rica\"]
";
    let config = config::parse(&toml, &account(), &bestiary()).unwrap();
    let team = &config.teams[0];
    assert_eq!(
        (team.name.as_str(), &team.members[..]),
        ("arena", &[1, 2][..])
    );
    assert_eq!(team.enemies, [169, 90]);
    let boosts: Vec<_> = team.boosts.iter().map(|b| (b.booster, b.target)).collect();
    assert_eq!(boosts, [(1, None), (2, Some(1))]);

    let bad = toml.replace("\"Pyro -> Rica\"", "\"Pyro -> Lushen\"");
    let err = config::parse(&bad, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("Lushen is not a member of the team"), "{err}");
}

#[test]
fn ticks_max_zero_is_an_error() {
    let toml = "mode = \"priority\"\n[[monster]]\nname = \"Rica\"\
        \nfocus = \"SPD\"\npriority = 1\nticks_max = 0\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("ticks_max must be at least 1"), "{err}");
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
        ..Default::default()
    };
    let toml = format!(
        r#"
mode = "{mode}"
[[monster]]
name = "Rica"
focus = "SPD"
priority = 1
min = {{ HP = 18500 }}
weights = {{ HP = 1, SPD = 1 }}
[[monster]]
name = "Pyro"
focus = "SPD"
priority = 2
sets = [["Will", "Will", "Will"]]
weights = {{ HP = 1, SPD = 0 }}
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
                search::best_build(&t.monster, &pool, &GearPool::default(), &t.criteria)
            else {
                panic!("{a:?}")
            };
            stats::score(
                &t.monster,
                &stats::sheet_with_intangible(&t.monster, &runes_of(account, a)),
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

/// Chaque build trouvé respecte ses critères de base : `best_build` sur ses seules 6 runes et son
/// équipement le retrouve, avec le même score. Aucune rune ni aucun artefact n'est pris deux fois.
fn assert_valid(account: &Account, config: &Config, result: &[Assignment]) {
    let mut seen = std::collections::HashSet::new();
    let mut seen_artifacts = std::collections::HashSet::new();
    for a in result {
        assert!(
            a.runes.iter().all(|id| seen.insert(*id)),
            "duplicate rune: {a:?}"
        );
        assert!(
            a.artifacts.iter().all(|id| seen_artifacts.insert(*id)),
            "duplicate artifact: {a:?}"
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
        // Les poids de la recherche : −1 partout pour un `negliger`.
        let c = search::BuildCriteria {
            weights: a.criteria.weights,
            ..t.criteria.clone()
        };
        let worn = assign::loadout(account, a);
        let artifacts: Vec<&Artifact> = worn.artifacts.iter().flatten().copied().collect();
        let relics: Vec<&Relic> = worn.relic.into_iter().collect();
        let gear = GearPool {
            artifacts: &artifacts,
            relics: &relics,
        };
        match search::best_build(&t.monster, &own, &gear, &c) {
            SearchOutcome::Found { score: s, .. } => assert!((s - score).abs() < 1e-9, "{a:?}"),
            other => panic!("{} outside the criteria: {other:?}", a.name),
        }
    }
}

#[test]
fn balance_raises_second_monster_without_breaking_criteria() {
    let (account, config) = balance_case("balanced");
    let before = assign::solve_priority(&account, &config, None);
    let (rel, before) = objective(&account, &config, &before);
    assert_eq!(rel[0], 1.0);
    assert!(rel[1] < 0.01, "{rel:?}");

    let balanced = assign::optimize(&account, &config, None);
    assert_valid(&account, &config, &balanced);
    let (rel, after) = objective(&account, &config, &balanced);
    assert!(after > before + 0.3, "{before} → {after}");
    assert!(rel[1] >= 0.5, "{rel:?}");
    // Rica garde juste assez de runes PV pour son minimum, et prend la Violent libre.
    let rica = get(&balanced, 1);
    assert!(
        stats::sheet_stats(&account.monsters[0], &runes_of(&account, rica), None)[Sheet::Hp]
            >= 18500.0
    );
    assert!(rica.runes.contains(&31), "{rica:?}");
}

#[test]
fn glouton_alias_is_the_priority_mode() {
    let (account, config) = balance_case("glouton");
    assert!(config.mode == config::Mode::Priority);
    let result = assign::optimize(&account, &config, None);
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
    let toml = std::fs::read_to_string("tests/fixtures/criteria.toml")
        .unwrap()
        .replace("\"priority\"", "\"balanced\"");
    let config = config::parse(&toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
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
    let toml = std::fs::read_to_string("tests/fixtures/criteria.toml")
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
    let toml = "mode = \"priority\"
[[monster]]
name = \"Veromos\"
focus = \"SPD\"
priority = 1
weights = { SPD = 1 }
[[monster]]
name = \"Rica\"
focus = \"SPD\"
priority = 2
";
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::equipped_builds(&account, &config);
    let veromos = get(&result, 4);
    assert_eq!(veromos.runes, [41, 42, 43, 44, 45, 46]);
    let SearchOutcome::Found { build, .. } = veromos.outcome else {
        panic!("{veromos:?}");
    };
    assert_eq!(build.runes, [41, 42, 43, 44, 45, 46]);
    assert_eq!(
        get(&result, 1).outcome,
        SearchOutcome::NoBuild {
            reason: "0 of 6 runes equipped".into()
        }
    );

    let r = swrayon::report::build(&account, &bestiary(), &config.teams, &result);
    assert_eq!(r.removal_cost, 0);
    assert!(r.donors.is_empty());
    assert!(
        r.monsters[0]
            .runes
            .iter()
            .all(|r| r.origin == swrayon::report::Origin::Equipped)
    );
}

#[test]
fn intangible_is_not_a_requested_set() {
    let toml = "mode = \"priority\"\n[[monster]]\nname = \"Rica\"\
        \nfocus = \"SPD\"\npriority = 1\nsets = [[\"Intangible\"]]\n";
    let err = config::parse(toml, &account(), &bestiary()).unwrap_err();
    assert!(err.contains("Intangible is not requested"), "{err}");
}

/// Seule, Rica (n°1, poids SPD) prendrait la rune 52 (slot 2, SPD +25) ; Pyro (n°2) ne
/// tiendrait plus alors ses 270 de vitesse, qui la demandent (275 avec, 265 sans). Rica prend
/// une rune SPD moins bonne et Pyro passe.
#[test]
fn priority_backtracks_to_leave_the_second_a_build() {
    let toml = r#"
excluded = ["Veromos"]
[[monster]]
name = "Rica"
focus = "SPD"
priority = 1
weights = { SPD = 1 }
[[monster]]
name = "Pyro"
focus = "SPD"
priority = 2
weights = { HP = 1 }
speed_tune = ["Pyro >= 270"]
"#;
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let rica_t = &config.targets[0];
    let SearchOutcome::Found { score: alone, .. } = search::best_build(
        &rica_t.monster,
        &assign::pool(&account, &config),
        &GearPool::default(),
        &rica_t.criteria,
    ) else {
        panic!("Rica without a build alone");
    };

    let result = assign::optimize(&account, &config, None);
    assert_valid(&account, &config, &result);
    let (rica, pyro) = (get(&result, 1), get(&result, 2));
    let SearchOutcome::Found { score, .. } = rica.outcome else {
        panic!("{rica:?}");
    };
    assert!(score < alone - 1e-9, "{score} vs {alone}");
    assert!(
        matches!(pyro.outcome, SearchOutcome::Found { .. }),
        "{pyro:?}"
    );
    assert!(pyro.runes.contains(&52), "{pyro:?}");
    assert!(speed(&account, pyro, &account.monsters[1]) >= 270.0);
}

/// Même conflit, avec Lushen (poids PV) entre les deux : les builds de Rica qui prennent la
/// rune 52 laissent Pyro sans build. La vérification en avance les rejette sans faire chercher
/// Lushen, qui n'essaie qu'un build ; le résultat reste l'optimum exact.
#[test]
fn look_ahead_rejects_a_head_build_without_issue() {
    let toml = r#"
excluded = ["Veromos"]
[[monster]]
name = "Rica"
focus = "SPD"
priority = 1
weights = { SPD = 1 }
[[monster]]
name = "Lushen"
focus = "SPD"
priority = 2
weights = { HP = 1 }
[[monster]]
name = "Pyro"
focus = "SPD"
priority = 3
weights = { HP = 1 }
speed_tune = ["Pyro >= 270"]
"#;
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    assert_valid(&account, &config, &result);
    let (rica, lushen, pyro) = (get(&result, 1), get(&result, 3), get(&result, 2));
    assert!(rica.trace.rejected > 0, "{:?}", rica.trace);
    assert_eq!(lushen.trace.tried, 1, "{:?}", lushen.trace);
    assert!(pyro.runes.contains(&52), "{pyro:?}");

    // Le résultat exact : Rica a son meilleur build sans la rune 52, Lushen le sien sur le reste.
    let rica_t = &config.targets[0];
    let pool: Vec<&Rune> = assign::pool(&account, &config)
        .into_iter()
        .filter(|r| r.id != 52)
        .collect();
    let SearchOutcome::Found { build, .. } = search::best_build(
        &rica_t.monster,
        &pool,
        &GearPool::default(),
        &rica_t.criteria,
    ) else {
        panic!("Rica without a build without rune 52");
    };
    assert_eq!(rica.runes, build.runes.to_vec());
    assert!(
        lushen.runes.iter().all(|id| (31..=36).contains(id)),
        "{lushen:?}"
    );
}

/// Pyro (n°1, poids SPD) joue au tick 6, l'ennemi (200) au tick 8. Rica (n°2, poids PV) qui
/// prendrait toutes les runes PV jouerait après l'ennemi : cut. Elle garde assez de vitesse
/// (200 ou plus) pour jouer avant lui.
#[test]
fn priority_avoids_a_cut() {
    let toml = r#"
excluded = ["Veromos"]
[[monster]]
name = "Pyro"
focus = "SPD"
priority = 1
weights = { SPD = 1 }
[[monster]]
name = "Rica"
focus = "SPD"
priority = 2
weights = { HP = 1 }
[[team]]
name = "e"
content = "arena"
members = ["Pyro", "Rica"]
enemies = [200]
"#;
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let cut = |result: &[Assignment]| {
        swrayon::report::build(&account, &bestiary(), &config.teams, result).teams[0]
            .order
            .cut
            .clone()
    };

    let result = assign::optimize(&account, &config, None);
    assert_valid(&account, &config, &result);
    assert_eq!(cut(&result), None);
    let rica = get(&result, 1);
    let rica_speed = speed(&account, rica, &account.monsters[0]);
    assert!((200.0..210.0).contains(&rica_speed), "{rica_speed}");
    // Le plus de PV possible à cette vitesse : 3 runes PV, la rune SPD du slot 2.
    assert_eq!(
        rica.runes
            .iter()
            .filter(|id| (31..=36).contains(*id))
            .count(),
        3,
        "{rica:?}"
    );
}

/// Lushen porte les runes 11 à 16 (vitesse de combat 251).
fn lushen_account() -> Account {
    let mut account = account();
    for r in account
        .runes
        .iter_mut()
        .filter(|r| (11..=16).contains(&r.id))
    {
        r.owner = Some(3);
    }
    account
}

#[test]
fn kept_monster_is_untouched_and_its_speed_binds() {
    let toml = r#"
excluded = ["Veromos"]
[[monster]]
name = "Lushen"
rune_mode = "keep"
weights = { HP = 1 }
[[monster]]
name = "Rica"
focus = "SPD"
priority = 1
weights = { SPD = 1 }
[[team]]
name = "e"
content = "arena"
members = ["Lushen", "Rica"]
preset = false
speed_tune = ["Lushen >= Rica + 1"]
"#;
    let account = lushen_account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    let lushen = get(&result, 3);
    assert_eq!(lushen.runes, [11, 12, 13, 14, 15, 16]);
    assert_eq!(speed(&account, lushen, &account.monsters[2]), 251.0);
    let rica = get(&result, 1);
    assert!(
        !rica.runes.iter().any(|id| (11..=16).contains(id)),
        "{rica:?}"
    );
    // Sans le plafond de 250, Rica (poids SPD) aurait pris la 52 : 257.
    assert_eq!(speed(&account, rica, &account.monsters[0]), 247.0);

    let r = swrayon::report::build(&account, &bestiary(), &config.teams, &result);
    let lushen = r.monsters.iter().find(|m| m.unit_id == 3).unwrap();
    assert!(
        lushen
            .runes
            .iter()
            .all(|r| r.origin == swrayon::report::Origin::Equipped)
    );
    assert_eq!(lushen.removal_cost, 0);
}

/// L'ennemi (400, ticks 4 et 8) joue toujours entre Rica (tick 6) et Pyro (tick 9 ou 10) : pas
/// de solution sans cut, repli. Les speed tunes tiennent encore de bout en bout : Rica (n°1,
/// poids PV) ne descend pas sous les 150 + 90 que Pyro (n°2) impose derrière elle, sinon Pyro
/// n'aurait aucune vitesse permise.
#[test]
fn fallback_keeps_the_speed_tune_chain_through_unplaced_members() {
    let toml = r#"
excluded = ["Veromos"]
[[monster]]
name = "Rica"
focus = "SPD"
priority = 1
weights = { HP = 1 }
[[monster]]
name = "Pyro"
focus = "SPD"
priority = 2
weights = { HP = 1 }
[[team]]
name = "e"
content = "arena"
members = ["Rica", "Pyro"]
enemies = [400]
speed_tune = ["Rica >= Pyro + 90", "Pyro >= 150"]
"#;
    let account = account();
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    let rica = get(&result, 1);
    let pyro = get(&result, 2);
    assert!(
        matches!(pyro.outcome, SearchOutcome::Found { .. }),
        "{:?}",
        pyro.outcome
    );
    let rica_speed = speed(&account, rica, &account.monsters[0]);
    let pyro_speed = speed(&account, pyro, &account.monsters[1]);
    assert!(pyro_speed >= 150.0, "{pyro_speed}");
    assert!(
        rica_speed >= pyro_speed + 90.0,
        "{rica_speed} < {pyro_speed} + 90"
    );
}

#[test]
fn neglected_monster_keeps_passing_runes_or_takes_a_bare_build() {
    let toml = |rule: &str| {
        let head =
            "excluded = [\"Veromos\"]\n[[monster]]\nname = \"Lushen\"\nrune_mode = \"neglect\"";
        format!("{head}\n{rule}\n")
    };
    let account = lushen_account();
    // Ses runes passent : il les garde.
    let config = config::parse(
        &toml("speed_tune = [\"Lushen >= 200\"]"),
        &account,
        &bestiary(),
    )
    .unwrap();
    let result = assign::optimize(&account, &config, None);
    assert_eq!(get(&result, 3).runes, [11, 12, 13, 14, 15, 16]);

    // 25 048 PV avec elles, 30 000 demandés : le build le plus modeste qui passe. La rune 32
    // (slot 2, PV% 63 + 30) suffit, pour moins de rolls que deux runes PV% 30 ailleurs.
    let config = config::parse(&toml("min = { HP = 30000 }"), &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    assert_valid(&account, &config, &result);
    let lushen = get(&result, 3);
    assert!(
        matches!(lushen.outcome, SearchOutcome::Found { .. }),
        "{lushen:?}"
    );
    let runes = runes_of(&account, lushen);
    assert!(stats::sheet_stats(&account.monsters[2], &runes, None)[Sheet::Hp] >= 30000.0);
    let tanks: Vec<u64> = lushen
        .runes
        .iter()
        .copied()
        .filter(|id| (31..=36).contains(id))
        .collect();
    assert_eq!(tanks, [32], "{lushen:?}");
}

#[test]
fn phenotype_sets_main_stats_and_runage() {
    use swrayon::config::{Mode, RuneMode};
    let toml = r#"
[[monster]]
name = "Rica"
focus = "SPD"
priority = 1
phenotype = "nuker"
slot4 = ["CR"]
[[monster]]
name = "Pyro"
phenotype = "trash_speed"
[[monster]]
name = "Lushen"
focus = "SPD"
phenotype = "trash"
rune_mode = "optimize"
priority = 3
"#;
    let config = config::parse(toml, &account(), &bestiary()).unwrap();
    assert_eq!(config.mode, Mode::Priority);
    let [rica, pyro, lushen] = &config.targets[..] else {
        panic!("3 monsters expected");
    };
    let c = &rica.criteria;
    assert_eq!(
        (&c.slot2[..], &c.slot4[..], &c.slot6[..], rica.rune_mode),
        (
            &[Stat::AtkPct][..],
            &[Stat::Cr][..],
            &[Stat::AtkPct][..],
            RuneMode::Optimize
        )
    );
    let c = &pyro.criteria;
    assert_eq!(
        (&c.slot2[..], c.slot4.len(), c.slot6.len(), pyro.rune_mode),
        (&[Stat::Spd][..], 0, 0, RuneMode::Neglect)
    );
    assert_eq!(lushen.rune_mode, RuneMode::Optimize);
    assert!(lushen.criteria.slot2.is_empty());

    let err = config::parse(
        "[[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\nphenotype = \"swift_nuker\"\n",
        &account(),
        &bestiary(),
    )
    .unwrap_err();
    assert!(err.contains("missing priority"), "{err}");
    let config = config::parse(
        "mode = \"priority\"\n[[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\npriority = 1\n",
        &account(),
        &bestiary(),
    )
    .unwrap();
    assert_eq!(config.mode, Mode::Priority);
}

fn hp_artifact(id: u64, element: u8, value: f64, owner: Option<u64>) -> Artifact {
    Artifact {
        id,
        slot: 1,
        element,
        archetype: 0,
        intangible: false,
        rank: 5,
        level: 15,
        main: Some((Stat::Hp, value)),
        effects: Vec::new(),
        owner,
    }
}

/// La recherche donne à Pyro (Feu, poids PV) le meilleur artefact de feu libre et la relique PV :
/// ni celui de Veromos, exclu, ni l'intangible, ni celui d'un autre élément. Le rapport compte
/// sa fiche et son score avec cet équipement.
#[test]
fn search_picks_artifacts_and_relic_from_the_pool() {
    let mut account = account();
    let mut intangible = hp_artifact(4, 2, 9000.0, None);
    intangible.intangible = true;
    account.artifacts = vec![
        hp_artifact(1, 2, 1500.0, None),
        hp_artifact(2, 2, 1200.0, Some(3)),
        hp_artifact(3, 2, 5000.0, Some(4)),
        intangible,
        hp_artifact(5, 3, 3000.0, None),
    ];
    account.relics = vec![Relic {
        id: 9,
        family: RelicFamily::Primal,
        stat: RelicStat::Atk,
        upgrade: 15,
        main: Some((Stat::HpPct, 20.0)),
        threshold: 500.0,
        bonus: 2.0,
        engraved: vec![3],
    }];
    let toml = "excluded = [\"Veromos\"]\n[[monster]]\nname = \"Pyro\"\
        \nfocus = \"SPD\"\npriority = 1\n\
                weights = { HP = 1 }";
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    let pyro = get(&result, 2);
    let SearchOutcome::Found { build, score } = pyro.outcome else {
        panic!("{pyro:?}");
    };
    assert_eq!(build.artifacts, [Some(1), None]);
    assert_eq!(build.relic, Some(9));
    assert_eq!((pyro.artifacts.clone(), pyro.relic), (vec![1], Some(9)));
    let r = report::build(&account, &bestiary(), &config.teams, &result);
    let base = account.monsters[1].base[Sheet::Hp];
    let runes = stats::sheet_with_intangible(&account.monsters[1], &runes_of(&account, pyro));
    assert!((r.monsters[0].stats[0].1 - (runes[Sheet::Hp] + 1500.0 + 0.2 * base)).abs() < 1e-6);
    assert!(
        (r.monsters[0].score - score).abs() < 1e-9,
        "{} vs {score}",
        r.monsters[0].score
    );
}

/// Rica (n°1) et Pyro (n°2), toutes deux de Feu et au poids PV, veulent l'artefact 1 (PV 1 500)
/// plutôt que le 2 (PV 1 200) : Rica, prioritaire, le prend, Pyro a le 2.
#[test]
fn two_monsters_never_share_an_artifact() {
    let mut account = account();
    account.artifacts = vec![
        hp_artifact(1, 2, 1500.0, None),
        hp_artifact(2, 2, 1200.0, None),
    ];
    let toml = "excluded = [\"Veromos\"]
[[monster]]
name = \"Rica\"
focus = \"SPD\"
priority = 1
weights = { HP = 1 }
[[monster]]
name = \"Pyro\"
focus = \"SPD\"
priority = 2
weights = { HP = 1 }
";
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    assert_eq!(get(&result, 1).artifacts, [1]);
    assert_eq!(get(&result, 2).artifacts, [2]);
}

/// Même duel, mais Pyro exige 26 400 PV : avec les runes que Rica lui laisse (25 048 PV), seul
/// l'artefact 1 (+1 500) les donne. Rica garde ses 6 runes PV et cède l'artefact 1 (−300 PV),
/// plutôt que de céder une rune PV (−3 000 PV) en gardant l'artefact : le retour en arrière
/// revoit son équipement, pas seulement ses runes.
#[test]
fn first_monster_gives_up_its_best_artifact_for_the_second() {
    let mut account = account();
    account.artifacts = vec![
        hp_artifact(1, 2, 1500.0, None),
        hp_artifact(2, 2, 1200.0, None),
    ];
    let toml = "excluded = [\"Veromos\"]
[[monster]]
name = \"Rica\"
focus = \"SPD\"
priority = 1
weights = { HP = 1 }
[[monster]]
name = \"Pyro\"
focus = \"SPD\"
priority = 2
weights = { HP = 1 }
min = { HP = 26400 }
";
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    assert_valid(&account, &config, &result);
    let (rica, pyro) = (get(&result, 1), get(&result, 2));
    assert_eq!(
        (&rica.artifacts[..], &pyro.artifacts[..]),
        (&[2][..], &[1][..])
    );
    assert!(
        rica.runes.iter().all(|id| (31..=36).contains(id)),
        "{rica:?}"
    );
    let pyro_hp = stats::sheet_with_gear(
        &account.monsters[1],
        &runes_of(&account, pyro),
        &assign::loadout(&account, pyro),
    )[Sheet::Hp];
    assert!(pyro_hp >= 26400.0, "{pyro_hp}");

    // L'optimum exact pour Rica : son meilleur build sans l'artefact 1.
    let rica_t = &config.targets[0];
    let without: Vec<&Artifact> = account.artifacts.iter().filter(|a| a.id != 1).collect();
    let gear = GearPool {
        artifacts: &without,
        relics: &[],
    };
    let SearchOutcome::Found { score: best, .. } = search::best_build(
        &rica_t.monster,
        &assign::pool(&account, &config),
        &gear,
        &rica_t.criteria,
    ) else {
        panic!("Rica without a build");
    };
    let SearchOutcome::Found { score, .. } = rica.outcome else {
        panic!("{rica:?}");
    };
    assert!((score - best).abs() < 1e-9, "{score} vs {best}");
}

/// `proposals = 3` : trois builds aux artefacts différents, du meilleur au moins bon ; le
/// premier est le build affecté. Le rapport les liste.
#[test]
fn proposals_give_different_artifact_pairs() {
    let mut account = account();
    account.artifacts = vec![
        hp_artifact(1, 2, 1500.0, None),
        hp_artifact(2, 2, 1200.0, None),
        hp_artifact(3, 2, 1000.0, None),
    ];
    let toml = "excluded = [\"Veromos\"]
[[monster]]
name = \"Pyro\"
focus = \"SPD\"
priority = 1
weights = { HP = 1 }
proposals = 3
";
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    let pyro = get(&result, 2);
    let SearchOutcome::Found { build, .. } = pyro.outcome else {
        panic!("{pyro:?}");
    };
    let pairs: Vec<[Option<u64>; 2]> = pyro.proposals.iter().map(|b| b.artifacts).collect();
    assert_eq!(pairs, [[Some(1), None], [Some(2), None], [Some(3), None]]);
    assert_eq!(pyro.proposals[0], build);

    let r = report::build(&account, &bestiary(), &config.teams, &result);
    let m = &r.monsters[0];
    assert_eq!(m.proposals.len(), 3);
    assert!((m.proposals[0].score - m.score).abs() < 1e-9);
    assert!(m.proposals[1].score < m.proposals[0].score);
    let text = report::render(&r);
    assert!(text.contains("   Proposals:\n     1. score "), "{text}");

    let err = config::parse(&toml.replace("= 3", "= 0"), &account, &bestiary()).unwrap_err();
    assert!(err.contains("proposals must be at least 1"), "{err}");
}

/// Rica (n°1, poids SPD, 26 400 PV min) n'atteint son minimum avec ses runes rapides que grâce à
/// l'artefact 1 ; Pyro (n°2, poids SPD) prend ensuite la vitesse la plus haute que permet
/// « Rica >= Pyro + 3 ». Sans l'artefact 1, Rica devrait poser une rune PV et passerait sous la
/// vitesse de Pyro + 3 : une telle proposition casserait le speed tune, elle n'est pas faite.
#[test]
fn proposals_keep_the_speed_tunes_against_final_speeds() {
    let mut account = account();
    account.artifacts = vec![
        hp_artifact(1, 2, 1500.0, None),
        hp_artifact(2, 2, 1200.0, None),
    ];
    let toml = "excluded = [\"Veromos\"]
[[monster]]
name = \"Rica\"
focus = \"SPD\"
priority = 1
weights = { SPD = 1 }
min = { HP = 26400 }
proposals = 2
[[monster]]
name = \"Pyro\"
focus = \"SPD\"
priority = 2
weights = { SPD = 1 }
[[team]]
name = \"e\"
content = \"arena\"
members = [\"Rica\", \"Pyro\"]
speed_tune = [\"Rica >= Pyro + 3\"]
";
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    assert_valid(&account, &config, &result);
    let (rica, pyro) = (get(&result, 1), get(&result, 2));
    assert_eq!(rica.artifacts, [1]);
    let pyro_speed = speed(&account, pyro, &account.monsters[1]).floor();
    for p in &rica.proposals {
        let worn: Vec<&Rune> = p
            .runes
            .iter()
            .map(|id| account.runes.iter().find(|r| r.id == *id).unwrap())
            .collect();
        let v = assign::combat_speed(&account.monsters[0], &worn, &rica.criteria).floor();
        assert!(v >= pyro_speed + 3.0, "{v} < {pyro_speed} + 3: {p:?}");
    }
    // Aucun build sans l'artefact 1 ne tient : seule reste la proposition affectée.
    assert_eq!(rica.proposals.len(), 1, "{:?}", rica.proposals);
}

fn of_team(result: &[Assignment], unit_id: u64, team: Option<usize>) -> &Assignment {
    result
        .iter()
        .find(|a| a.unit_id == unit_id && a.team == team)
        .unwrap()
}

const PRESET_TEAMS: &str = "excluded = [\"Veromos\"]
[[monster]]
name = \"Rica\"
focus = \"SPD\"
priority = 1
slot2 = [\"SPD\"]
weights = { SPD = 1, HP = 1 }
[[monster]]
name = \"Pyro\"
focus = \"SPD\"
priority = 2
weights = { SPD = 1, HP = 1 }
[[team]]
name = \"a\"
content = \"arena\"
members = [\"Rica\"]
[[team]]
name = \"b\"
content = \"arena\"
members = [\"Rica\", \"Pyro\"]
";

/// Rica est dans deux équipes en preset : deux builds, qui se partagent la rune 52 et un
/// artefact. Dans l'équipe b, Pyro ne prend ni la rune 52 ni l'artefact de Rica.
#[test]
fn monster_in_two_preset_teams_gets_two_builds_that_share_gear() {
    let mut account = account();
    account.artifacts = vec![
        hp_artifact(1, 2, 1500.0, None),
        hp_artifact(2, 2, 1200.0, None),
    ];
    let config = config::parse(PRESET_TEAMS, &account, &bestiary()).unwrap();
    assert_eq!(config.targets.len(), 3);
    let result = assign::optimize(&account, &config, None);
    assert_eq!(result.len(), 3);
    // Ordre : les équipes dans l'ordre du fichier, chacune dans l'ordre de traitement.
    let order: Vec<_> = result.iter().map(|a| (a.unit_id, a.team)).collect();
    assert_eq!(order, [(1, Some(0)), (1, Some(1)), (2, Some(1))]);
    let (a, b, pyro) = (
        of_team(&result, 1, Some(0)),
        of_team(&result, 1, Some(1)),
        of_team(&result, 2, Some(1)),
    );
    assert!(a.runes.contains(&52) && b.runes.contains(&52));
    assert_eq!(a.artifacts, [1]);
    assert_eq!(b.artifacts, [1]);
    // Dans une équipe, rien ne se partage.
    assert!(!pyro.runes.contains(&52));
    assert!(pyro.runes.iter().all(|r| !b.runes.contains(r)));
    assert_eq!(pyro.artifacts, [2]);
}

/// Deux équipes sans preset qui partagent un monstre : l'erreur ; une seule sans preset, ou en
/// preset, ne la donne pas.
#[test]
fn two_teams_without_preset_cannot_share_a_monster() {
    let account = account();
    let without = PRESET_TEAMS.replace(
        "members = [\"Rica\"]",
        "members = [\"Rica\"]\npreset = false",
    );
    let two = without.replace(
        "members = [\"Rica\", \"Pyro\"]",
        "members = [\"Rica\", \"Pyro\"]\npreset = false",
    );
    let err = config::parse(&two, &account, &bestiary()).unwrap_err();
    assert!(err.contains("Rica already belongs to team a"), "{err}");
    assert!(config::parse(&without, &account, &bestiary()).is_ok());
    assert!(config::parse(PRESET_TEAMS, &account, &bestiary()).is_ok());
}

/// Une équipe sans preset garde l'exclusivité physique avec les monstres hors équipe ; une équipe
/// en preset ne leur prend ni ne leur laisse rien.
#[test]
fn physical_layer_stays_exclusive_and_presets_ignore_it() {
    let account = account();
    let toml = "excluded = [\"Veromos\"]
[[monster]]
name = \"Rica\"
focus = \"SPD\"
priority = 1
slot2 = [\"SPD\"]
weights = { SPD = 1 }
[[monster]]
name = \"Pyro\"
focus = \"SPD\"
priority = 2
slot2 = [\"SPD\"]
weights = { SPD = 1 }
[[monster]]
name = \"Lushen\"
focus = \"SPD\"
priority = 3
slot2 = [\"SPD\"]
weights = { SPD = 1 }
[[team]]
name = \"p\"
content = \"arena\"
members = [\"Pyro\"]
[[team]]
name = \"phys\"
content = \"arena\"
preset = false
members = [\"Lushen\"]
";
    let config = config::parse(toml, &account, &bestiary()).unwrap();
    let result = assign::optimize(&account, &config, None);
    // La couche physique d'abord : Rica (hors équipe) puis Lushen ; puis l'équipe p.
    let order: Vec<_> = result.iter().map(|a| (a.unit_id, a.team)).collect();
    assert_eq!(order, [(1, None), (3, Some(1)), (2, Some(0))]);
    let rica = of_team(&result, 1, None);
    let lushen = of_team(&result, 3, Some(1));
    let pyro = of_team(&result, 2, Some(0));
    assert!(rica.runes.contains(&52));
    assert!(!lushen.runes.contains(&52));
    assert!(pyro.runes.contains(&52), "{pyro:?}");
}

// Contrainte de kill : un étage d'une vague, un mannequin seul (DEF 0, SPD 1 : il ne joue
// jamais avant la fin de la séquence) ; Pyro frappe d'un S1 à 1 × ses PV max.

fn dummy_floor(hp: u32) -> Dungeons {
    let dummy = Enemy {
        name: "Dummy".into(),
        hp,
        def: 0,
        spd: 1,
        ..Enemy::default()
    };
    Dungeons(vec![Floor {
        name: "Test B1".into(),
        waves: vec![vec![dummy]],
    }])
}

fn body_slam() -> Skills {
    serde_json::from_str(
        r#"[{"com2us_id": 777, "name": "Body Slam", "slot": 1, "passive": false, "hits": 1,
        "multiplier_formula": "{MAX HP}", "multiplier_formula_raw": [["ATTACK_TOT_HP", "*", 1.0]],
        "upgrades": []}]"#,
    )
    .unwrap()
}

/// Pyro porte le S1 de `body_slam`.
fn kill_account() -> Account {
    let mut account = account();
    account.monsters[1].skills = vec![(777, 1)];
    account
}

/// `members` contre le mannequin, Pyro seul à frapper.
fn kill_toml(monsters: &str, members: &str) -> CriteriaFile {
    kill_toml_turns(monsters, members, r#""Pyro S1 -> Dummy""#)
}

/// `members` contre le mannequin, avec ces tours.
fn kill_toml_turns(monsters: &str, members: &str, turns: &str) -> CriteriaFile {
    let toml = format!(
        r#"excluded = ["Veromos"]
{monsters}
[[team]]
name = "test"
content = "dungeon"
dungeon = "Test B1"
members = [{members}]
[[team.wave]]
wave = 1
turns = [{turns}]
"#
    );
    toml::from_str(&toml).unwrap()
}

/// Les dégâts du S1 de Pyro avec `build` (contre un mannequin qui ne meurt pas).
fn slam_damage(account: &Account, raw: &CriteriaFile, skills: &Skills, build: &Build) -> u32 {
    let dungeons = dummy_floor(u32::MAX / 2);
    let config = config::resolve(raw, account, &bestiary(), Some(skills), Some(&dungeons)).unwrap();
    let entry = &raw.teams[0];
    let pyro = entry.members.iter().position(|n| n == "Pyro").unwrap();
    let t = config
        .targets
        .iter()
        .find(|t| t.monster.unit_id == 2)
        .unwrap();
    let runes: Vec<&Rune> = build
        .runes
        .iter()
        .map(|id| account.runes.iter().find(|r| r.id == *id).unwrap())
        .collect();
    let loadout = assign::build_loadout(account, build);
    let c = search::with_loadout(&t.monster, &loadout, &t.criteria);
    let member = Member {
        name: "Pyro",
        position: pyro,
        lead_cr: 0.0,
    };
    let fighter = combat::fighter(t, &member, &runes, &c, skills);
    let floor = &dungeons.0[0];
    let mut allies = combat::fighters(&config, entry, account, &bestiary(), skills, None).unwrap();
    allies[pyro] = fighter;
    let plan = combat::plan(entry, Some(floor), &entry.members).unwrap();
    let run = combat::simulate(&plan, &allies, floor, skills);
    run.waves[0].turns[0].hits[0].damage
}

/// Le solveur avec la contrainte de kill contre un mannequin de `hp` PV.
fn solve_kill(account: &Account, raw: &CriteriaFile, skills: &Skills, hp: u32) -> Vec<Assignment> {
    let dungeons = dummy_floor(hp);
    let config = config::resolve(raw, account, &bestiary(), Some(skills), Some(&dungeons)).unwrap();
    let kill = assign::KillCheck::new(raw, &config, &bestiary(), skills, &dungeons).unwrap();
    assert!(kill.teams[0].is_some(), "the team must be verified");
    assign::optimize(account, &config, Some(&kill))
}

fn found_build(a: &Assignment) -> (Build, f64) {
    match a.outcome {
        SearchOutcome::Found { build, score } => (build, score),
        _ => panic!("{a:?}"),
    }
}

/// Pyro (poids SPD) seul : son meilleur build ne tue pas le mannequin (PV = ses dégâts + 1).
/// Le solveur prend le premier build, par score décroissant, qui le tue : celui que donne une
/// énumération de tous ses builds (`search::Builds`) simulés un par un.
#[test]
fn kill_takes_the_next_build_that_clears_the_floor() {
    let account = kill_account();
    let skills = body_slam();
    let raw = kill_toml(
        "[[monster]]\nname = \"Pyro\"\nfocus = \"SPD\"\npriority = 1\nweights = { SPD = 1 }",
        "\"Pyro\"",
    );
    let free = dummy_floor(1);
    let config = config::resolve(&raw, &account, &bestiary(), Some(&skills), Some(&free)).unwrap();
    let alone = assign::optimize(&account, &config, None);
    let (best, best_score) = found_build(get(&alone, 2));
    let hp = slam_damage(&account, &raw, &skills, &best) + 1;

    // L'attendu, indépendamment du solveur : le premier build de l'énumération qui tue.
    let t = &config.targets[0];
    let pool = assign::pool(&account, &config);
    let builds = search::Builds::new(&t.monster, &pool, &GearPool::default(), &t.criteria);
    let expected = builds
        .take(5000)
        .find(|b| slam_damage(&account, &raw, &skills, b) >= hp)
        .expect("a build that kills");

    let result = solve_kill(&account, &raw, &skills, hp);
    let pyro = get(&result, 2);
    let (build, score) = found_build(pyro);
    assert_eq!(pyro.kill, None);
    assert_eq!(build.runes, expected.runes);
    assert!(score < best_score - 1e-9, "{score} vs {best_score}");
    assert!(slam_damage(&account, &raw, &skills, &build) >= hp);
}

/// Aucun build ne tue (10 millions de PV) : repli sur le meilleur build, et le rapport dit ce
/// qui manque.
#[test]
fn kill_fallback_reports_the_missing_damage() {
    let account = kill_account();
    let skills = body_slam();
    let raw = kill_toml(
        "[[monster]]\nname = \"Pyro\"\nfocus = \"SPD\"\npriority = 1\nweights = { SPD = 1 }",
        "\"Pyro\"",
    );
    let hp = 10_000_000;
    let result = solve_kill(&account, &raw, &skills, hp);
    let pyro = get(&result, 2);
    let (build, _) = found_build(pyro);

    let free = dummy_floor(hp);
    let config = config::resolve(&raw, &account, &bestiary(), Some(&skills), Some(&free)).unwrap();
    let (best, _) = found_build(get(&assign::optimize(&account, &config, None), 2));
    assert_eq!(build, best);
    let missing = u64::from(hp - slam_damage(&account, &raw, &skills, &best));
    let text = format!("wave 1: missing {} damage on Dummy", report::mana(missing));
    assert_eq!(pyro.kill.as_deref(), Some(text.as_str()));

    let r = report::build(&account, &bestiary(), &config.teams, &result);
    assert_eq!(r.teams[0].kill.as_deref(), Some(text.as_str()));
    assert!(
        report::render(&r).contains(&format!("Floor not cleared: {text}")),
        "{}",
        report::render(&r)
    );
}

/// Rica (n°1) et Pyro (n°2), de Feu et au poids PV, dans la même équipe : Rica prend
/// l'artefact 1 (PV +1 500), Pyro le 2 (+1 200), et Pyro ne tue pas (PV du mannequin = ses
/// dégâts + 1). Rica cède son meilleur artefact : avec le 1, Pyro tue. Ni Rica ni Pyro ne
/// changent de runes.
#[test]
fn kill_makes_a_member_give_up_its_best_artifact() {
    let mut account = kill_account();
    account.artifacts = vec![
        hp_artifact(1, 2, 1500.0, None),
        hp_artifact(2, 2, 1200.0, None),
    ];
    let skills = body_slam();
    let raw = kill_toml(
        "[[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\npriority = 1\nweights = { HP = 1 }\n\
         [[monster]]\nname = \"Pyro\"\nfocus = \"SPD\"\npriority = 2\nweights = { HP = 1 }",
        "\"Pyro\", \"Rica\"",
    );
    let free = dummy_floor(1);
    let config = config::resolve(&raw, &account, &bestiary(), Some(&skills), Some(&free)).unwrap();
    let alone = assign::optimize(&account, &config, None);
    let (rica0, pyro0) = (get(&alone, 1), get(&alone, 2));
    assert_eq!(
        (&rica0.artifacts[..], &pyro0.artifacts[..]),
        (&[1][..], &[2][..])
    );
    let (pyro_build, _) = found_build(pyro0);
    let hp = slam_damage(&account, &raw, &skills, &pyro_build) + 1;
    let with_best = Build {
        artifacts: [Some(1), None],
        ..pyro_build
    };
    assert!(slam_damage(&account, &raw, &skills, &with_best) >= hp);

    let result = solve_kill(&account, &raw, &skills, hp);
    let (rica, pyro) = (get(&result, 1), get(&result, 2));
    assert_eq!(
        (&rica.artifacts[..], &pyro.artifacts[..]),
        (&[2][..], &[1][..])
    );
    assert_eq!((&rica.runes, &pyro.runes), (&rica0.runes, &pyro0.runes));
    assert_eq!((rica.kill.as_deref(), pyro.kill.as_deref()), (None, None));
}

/// Pyro (n°1, poids SPD) frappe, Rica (n°2, poids PV) ne fait rien. Avec Rica au mieux (la
/// borne), un build de Pyro qui ne tue pas échoue déjà : il est rejeté sans faire chercher
/// Rica, qui n'essaie qu'un build, le dernier.
#[test]
fn kill_bound_rejects_a_head_build_without_searching_the_others() {
    let account = kill_account();
    let skills = body_slam();
    let raw = kill_toml(
        "[[monster]]\nname = \"Pyro\"\nfocus = \"SPD\"\npriority = 1\nweights = { SPD = 1 }\n\
         [[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\npriority = 2\nweights = { HP = 1 }",
        "\"Pyro\", \"Rica\"",
    );
    let free = dummy_floor(1);
    let config = config::resolve(&raw, &account, &bestiary(), Some(&skills), Some(&free)).unwrap();
    let (best, _) = found_build(get(&assign::optimize(&account, &config, None), 2));
    let hp = slam_damage(&account, &raw, &skills, &best) + 1;

    let result = solve_kill(&account, &raw, &skills, hp);
    let (pyro, rica) = (get(&result, 2), get(&result, 1));
    let (build, _) = found_build(pyro);
    assert!(slam_damage(&account, &raw, &skills, &build) >= hp);
    assert_eq!((pyro.kill.as_deref(), rica.kill.as_deref()), (None, None));
    assert!(pyro.trace.tried > 1, "{:?}", pyro.trace);
    assert_eq!(rica.trace.tried, 1, "{:?}", rica.trace);
}

/// Banc de la contrainte de kill : les critères résolus contre un mannequin de `hp` PV, pour
/// énumérer et simuler les builds des membres à la main.
struct Bench {
    account: Account,
    raw: CriteriaFile,
    skills: Skills,
    dungeons: Dungeons,
    config: Config,
}

impl Bench {
    fn new(account: Account, raw: CriteriaFile, hp: u32) -> Bench {
        let skills = body_slam();
        let dungeons = dummy_floor(hp);
        let config =
            config::resolve(&raw, &account, &bestiary(), Some(&skills), Some(&dungeons)).unwrap();
        Bench {
            account,
            raw,
            skills,
            dungeons,
            config,
        }
    }

    fn target(&self, unit: u64) -> &swrayon::config::ResolvedMonster {
        self.config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == unit && t.team == Some(0))
            .unwrap()
    }

    fn position(&self, unit: u64) -> usize {
        self.config.teams[0]
            .members
            .iter()
            .position(|&u| u == unit)
            .unwrap()
    }

    fn fighter(&self, unit: u64, build: &Build) -> combat::Fighter {
        let t = self.target(unit);
        let runes: Vec<&Rune> = build
            .runes
            .iter()
            .map(|id| self.account.runes.iter().find(|r| r.id == *id).unwrap())
            .collect();
        let c = search::with_loadout(
            &t.monster,
            &assign::build_loadout(&self.account, build),
            &t.criteria,
        );
        let member = Member {
            name: &self.raw.teams[0].members[self.position(unit)],
            position: self.position(unit),
            lead_cr: 0.0,
        };
        combat::fighter(t, &member, &runes, &c, &self.skills)
    }

    /// Le déroulé avec ces builds (les autres membres : runes en place), contre un mannequin de
    /// `hp` PV ; `bound` : dans l'ordre de la séquence (`combat::simulate_bound`).
    fn run(&self, builds: &[(u64, &Build)], hp: u32) -> swrayon::combat::Run {
        self.play(builds, hp, false)
    }

    fn play(&self, builds: &[(u64, &Build)], hp: u32, bound: bool) -> swrayon::combat::Run {
        let entry = &self.raw.teams[0];
        let mut allies = combat::fighters(
            &self.config,
            entry,
            &self.account,
            &bestiary(),
            &self.skills,
            None,
        )
        .unwrap();
        for (unit, build) in builds {
            allies[self.position(*unit)] = self.fighter(*unit, build);
        }
        let floor = &dummy_floor(hp).0[0];
        let plan = combat::plan(entry, Some(floor), &entry.members).unwrap();
        if bound {
            combat::simulate_bound(&plan, &allies, floor, &self.skills).unwrap()
        } else {
            combat::simulate(&plan, &allies, floor, &self.skills)
        }
    }

    /// Les dégâts des tours de `unit` avec `build`, dans l'ordre de la séquence quelles que
    /// soient les vitesses.
    fn damage(&self, unit: u64, build: &Build) -> u32 {
        let run = self.play(&[(unit, build)], u32::MAX / 2, true);
        let me = combat::Target::Ally(self.position(unit));
        run.waves[0]
            .turns
            .iter()
            .filter(|t| t.actor == me)
            .flat_map(|t| &t.hits)
            .map(|h| h.damage)
            .sum()
    }

    /// Tous les builds de `unit` sur le pool complet, par score décroissant. Sur un pool réduit,
    /// ce sont les mêmes, dans le même ordre, sans ceux qui prennent une rune retirée.
    fn builds(&self, unit: u64) -> Vec<(f64, Build)> {
        let t = self.target(unit);
        let pool = assign::pool(&self.account, &self.config);
        search::Builds::new(&t.monster, &pool, &GearPool::default(), &t.criteria)
            .take(5000)
            .map(|b| {
                let runes: Vec<&Rune> = b
                    .runes
                    .iter()
                    .map(|id| self.account.runes.iter().find(|r| r.id == *id).unwrap())
                    .collect();
                let score =
                    search::build_score(&t.monster, &runes, &Default::default(), &t.criteria);
                (score, b)
            })
            .collect()
    }

    fn solve(&self) -> Vec<Assignment> {
        let kill = assign::KillCheck::new(
            &self.raw,
            &self.config,
            &bestiary(),
            &self.skills,
            &self.dungeons,
        )
        .unwrap();
        assign::optimize(&self.account, &self.config, Some(&kill))
    }
}

fn disjoint(a: &Build, b: &Build) -> bool {
    a.runes.iter().all(|r| !b.runes.contains(r))
}

fn score_of(a: &Assignment) -> f64 {
    found_build(a).1
}

/// Pyro (n°1, poids SPD) frappe, Rica (n°2, poids PV), posée en dernier, ne fait rien : le
/// premier couple, dans l'ordre de priorité (Pyro par score, puis Rica par score), qui nettoie
/// l'étage, trouvé en simulant les couples un par un, est celui du solveur (aux égalités de
/// score près).
#[test]
fn kill_with_a_last_non_dealer_matches_brute_force() {
    let mut account = kill_account();
    account.monsters[1].skills = vec![(777, 1)];
    let raw = kill_toml(
        "[[monster]]\nname = \"Pyro\"\nfocus = \"SPD\"\npriority = 1\nweights = { SPD = 1 }\n\
         [[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\npriority = 2\nweights = { HP = 1 }",
        "\"Pyro\", \"Rica\"",
    );
    let probe = Bench::new(account.clone(), raw.clone(), 1);
    let pyro = probe.builds(2);
    let hp = probe.damage(2, &pyro[0].1) + 1;
    let bench = Bench::new(account, raw, hp);
    let rica = bench.builds(1);
    // Le vrai simulateur seul décide, couple par couple.
    let expected = pyro
        .iter()
        .find_map(|(sp, p)| {
            rica.iter()
                .filter(|(_, r)| disjoint(p, r))
                .find(|(_, r)| bench.run(&[(2, p), (1, r)], hp).failure().is_none())
                .map(|(sr, _)| (*sp, *sr))
        })
        .expect("a pair that clears the floor");

    let result = bench.solve();
    let (p, r) = (get(&result, 2), get(&result, 1));
    assert_eq!((p.kill.as_deref(), r.kill.as_deref()), (None, None));
    assert!(
        (score_of(p) - expected.0).abs() < 1e-9,
        "{} vs {}",
        score_of(p),
        expected.0
    );
    assert!(
        (score_of(r) - expected.1).abs() < 1e-9,
        "{} vs {}",
        score_of(r),
        expected.1
    );
    assert!(score_of(p) < pyro[0].0 - 1e-9);
}

/// Pyro (n°1) et Lushen (n°3) frappent, Rica (n°2, poids PV) entre eux ne fait rien mais prend
/// les runes PV dont Lushen a besoin. Le mannequin a 1 PV de plus que ce que Pyro et Lushen
/// font avec leurs meilleurs builds : Rica doit céder une rune PV. Résultat comparé au premier
/// triplet, dans l'ordre de priorité, qui nettoie l'étage.
#[test]
fn kill_backtracks_through_a_non_dealer_between_two_dealers() {
    let mut account = kill_account();
    account.monsters[2].skills = vec![(777, 1)];
    let raw = kill_toml_turns(
        "[[monster]]\nname = \"Pyro\"\nfocus = \"SPD\"\npriority = 1\nweights = { SPD = 1 }\n\
         [[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\npriority = 2\nweights = { HP = 1 }\n\
         [[monster]]\nname = \"Lushen\"\nfocus = \"SPD\"\npriority = 3\nweights = { SPD = 1 }",
        "\"Pyro\", \"Rica\", \"Lushen\"",
        r#""Pyro S1 -> Dummy", "Lushen S1 -> Dummy""#,
    );
    let probe = Bench::new(account.clone(), raw.clone(), 1);
    let (pyro, rica, lushen) = (probe.builds(2), probe.builds(1), probe.builds(3));
    let p0 = pyro[0].1;
    let r0 = rica.iter().find(|(_, r)| disjoint(&p0, r)).unwrap().1;
    let l0 = lushen
        .iter()
        .find(|(_, l)| disjoint(&p0, l) && disjoint(&r0, l))
        .unwrap()
        .1;
    let hp = probe.damage(2, &p0) + probe.damage(3, &l0) + 1;
    let bench = Bench::new(account, raw, hp);
    // Le vrai simulateur seul décide, triplet par triplet.
    let mut expected = None;
    'search: for (sp, p) in &pyro {
        for (sr, r) in rica.iter().filter(|(_, r)| disjoint(p, r)) {
            for (sl, l) in &lushen {
                if disjoint(p, l)
                    && disjoint(r, l)
                    && bench.run(&[(2, p), (1, r), (3, l)], hp).failure().is_none()
                {
                    expected = Some((*sp, *sr, *sl));
                    break 'search;
                }
            }
        }
    }
    let expected = expected.expect("a triple that clears the floor");

    let result = bench.solve();
    let (p, r, l) = (get(&result, 2), get(&result, 1), get(&result, 3));
    assert_eq!(p.kill, None);
    let got = (score_of(p), score_of(r), score_of(l));
    assert!(
        (got.0 - expected.0).abs() < 1e-9
            && (got.1 - expected.1).abs() < 1e-9
            && (got.2 - expected.2).abs() < 1e-9,
        "{got:?} vs {expected:?}"
    );
    // Rica a bien cédé quelque chose : son build n'est plus son meilleur.
    assert!(score_of(r) < rica.iter().find(|(_, r)| disjoint(&p0, r)).unwrap().0 - 1e-9);
}

/// Une séquence qu'aucun build ne peut jouer (Rica n'a pas de S1) ne contraint pas : Rica
/// garde son meilleur build, et le rapport dit pourquoi l'étage n'est pas nettoyé.
#[test]
fn kill_stops_checking_a_sequence_no_build_can_play() {
    let account = kill_account();
    let raw = kill_toml_turns(
        "[[monster]]\nname = \"Rica\"\nfocus = \"SPD\"\npriority = 1\nweights = { HP = 1 }",
        "\"Rica\"",
        r#""Rica S1 -> Dummy""#,
    );
    let bench = Bench::new(account, raw, 1000);
    let result = bench.solve();
    let rica = get(&result, 1);
    let best = assign::optimize(&bench.account, &bench.config, None);
    assert_eq!(found_build(rica).0, found_build(get(&best, 1)).0);
    assert_eq!(rica.kill.as_deref(), Some("wave 1: Rica has no skill S1"));
}
