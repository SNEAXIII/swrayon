use swrayon::combat::{
    ALLY_VARIANCE, CombatPlan, Condition, Failure, Fighter, FighterGear, PlannedTurn, Priority,
    PriorityTarget, Target, WavePlan, WaveStatus, simulate, simulate_bound, suggest_sequence,
};
use swrayon::config::{HpState, Team, element_name};
use swrayon::dungeons::{Dungeons, Enemy, Floor};
use swrayon::gear::{DmgMods, RelicBonus};
use swrayon::skills::{Skill, Skills};
use swrayon::turns;

fn skill(slot: i8, cooltime: Option<u8>) -> Skill {
    Skill {
        com2us_id: 1000 + slot as u32,
        name: format!("Skill {slot}"),
        slot,
        passive: false,
        hits: 1,
        multiplier_formula: String::new(),
        multiplier_formula_raw: vec![],
        upgrades: vec![],
        id: slot as u32,
        cooltime,
        aoe: false,
        effects: vec![],
    }
}

fn fighter(name: &str, position: usize, speed: u32) -> Fighter {
    Fighter {
        name: name.into(),
        position,
        max_hp: 10_000,
        hp: 10_000,
        atk: 1_000,
        def: 500,
        speed,
        crit_rate: 15.0,
        crit_dmg: 50.0,
        skills: vec![(skill(1, None), 1), (skill(2, Some(3)), 1)],
        ..Default::default()
    }
}

fn enemy(name: &str, hp: u32, spd: u32) -> Enemy {
    Enemy {
        name: name.into(),
        hp,
        def: 100,
        spd,
        ..Default::default()
    }
}

fn turn(actor: usize, slot: Option<u8>, enemy: usize) -> PlannedTurn {
    PlannedTurn {
        actor,
        slot,
        target: Target::Enemy(enemy),
        hp: None,
        no_kill: false,
        with: None,
    }
}

fn wave(n: usize, one_shot: bool, sequence: Option<Vec<PlannedTurn>>) -> WavePlan {
    WavePlan {
        wave: n,
        one_shot,
        objective: vec![0],
        sequence,
    }
}

fn plan(waves: Vec<WavePlan>, members: usize) -> CombatPlan {
    CombatPlan {
        tank: None,
        priorities: vec![vec![]; members],
        waves,
        low_hp: 30.0,
    }
}

fn floor(waves: Vec<Vec<Enemy>>) -> Floor {
    Floor {
        name: "Test B1".into(),
        waves,
    }
}

fn no_skills() -> Skills {
    Skills(vec![])
}

/// Prilea, Teshar, Konamiya, Luna, Homunculus de `tests/turns.rs`.
fn gb12_speeds() -> Vec<(String, u32)> {
    ["Prilea", "Teshar", "Konamiya", "Luna", "Homunculus"]
        .into_iter()
        .zip([205, 179, 171, 170, 117])
        .map(|(n, s)| (n.to_string(), s))
        .collect()
}

#[test]
fn allied_order_is_the_one_of_turns_simulate() {
    let speeds = gb12_speeds();
    let team = Team {
        name: "giants".into(),
        members: vec![1, 2, 3, 4, 5],
        preset: true,
        opens: 0,
        enemies: vec![169, 90],
        boosts: vec![],
    };
    let order = turns::simulate(&team, &speeds);
    assert!(order.turns.iter().any(|(_, n)| n.starts_with("Enemy 1")));

    let allies: Vec<Fighter> = speeds
        .iter()
        .enumerate()
        .map(|(i, (n, s))| fighter(n, i, *s))
        .collect();
    let index = |n: &str| allies.iter().position(|a| a.name == n);
    let sequence: Vec<PlannedTurn> = order
        .turns
        .iter()
        .filter_map(|(_, n)| index(n))
        .map(|a| turn(a, Some(1), 0))
        .collect();
    let floor = floor(vec![vec![enemy("Golem", 1, 169), enemy("Slow", 1, 90)]]);
    let plan = plan(vec![wave(1, false, Some(sequence))], 5);
    let run = simulate(&plan, &allies, &floor, &no_skills());

    // L'objectif vit : la séquence s'achève sur Missing, et tous les tours ont le même tick.
    assert!(matches!(
        run.failure(),
        Some(Failure::Missing { remaining }) if remaining == &[("Golem".to_string(), 1)]
    ));
    let played: Vec<(u32, String)> = run.waves[0]
        .turns
        .iter()
        .map(|t| {
            let name = match t.actor {
                Target::Ally(_) => t.actor_name.clone(),
                Target::Enemy(i) => format!("Enemy {} ({})", i + 1, [169, 90][i]),
            };
            (t.tick, name)
        })
        .collect();
    assert_eq!(played, order.turns);
}

#[test]
fn another_actor_than_expected_is_an_order_mismatch() {
    let allies = [fighter("Teshar", 0, 150), fighter("Luna", 1, 100)];
    let floor = floor(vec![vec![enemy("Kuhn", 10, 10)]]);
    // Teshar est le plus rapide, mais la séquence attend Luna.
    let plan = plan(vec![wave(1, false, Some(vec![turn(1, None, 0)]))], 2);
    let run = simulate(&plan, &allies, &floor, &no_skills());
    let failure = run.failure().cloned();
    assert_eq!(
        failure,
        Some(Failure::OrderMismatch {
            expected: "Luna".into(),
            actual: "Teshar".into()
        })
    );
    assert_eq!(failure.unwrap().to_string(), "expected Luna, Teshar plays");
    assert!(run.waves[0].turns.is_empty());
}

#[test]
fn equal_bars_let_the_expected_ally_play_with_a_placement_warning() {
    // Même vitesse : Sabrina, à gauche, jouerait d'abord ; la séquence attend Icaru.
    let mut allies = [fighter("Sabrina", 0, 150), fighter("Icaru", 1, 150)];
    for a in &mut allies {
        a.skills = vec![(skill(1, None), 1)];
    }
    let floor = floor(vec![vec![enemy("Wall", 1_000_000, 10)]]);
    let seq = vec![turn(1, None, 0), turn(0, None, 0)];
    let plan = plan(vec![wave(1, false, Some(seq))], 2);
    let run = simulate(&plan, &allies, &floor, &no_skills());
    let actors: Vec<&str> = run.waves[0]
        .turns
        .iter()
        .map(|t| t.actor_name.as_str())
        .collect();
    assert_eq!(actors[..2], ["Icaru", "Sabrina"]);
    assert!(
        run.waves[0]
            .warnings
            .iter()
            .any(|w| w == "Icaru and Sabrina have the same attack bar: place Icaru left of Sabrina")
    );
}

#[test]
fn one_shot_wave_is_cut_by_an_enemy_turn() {
    let allies = [fighter("Teshar", 0, 100)];
    let seq = vec![turn(0, Some(1), 0), turn(0, Some(1), 0)];
    // Le Golem (SPD 200) joue avant le second tour de Teshar.
    let floor = floor(vec![vec![enemy("Kuhn", 10, 200)]]);
    let one_shot = plan(vec![wave(1, true, Some(seq.clone()))], 1);
    let run = simulate(&one_shot, &allies, &floor, &no_skills());
    assert!(matches!(
        run.failure(),
        Some(Failure::Cut { enemy, .. }) if enemy == "Kuhn"
    ));
    // Sans one_shot, le même déroulé finit sur Missing, ennemi compris dans le journal.
    let open = plan(vec![wave(1, false, Some(seq))], 1);
    let run = simulate(&open, &allies, &floor, &no_skills());
    assert!(matches!(run.failure(), Some(Failure::Missing { .. })));
    assert!(
        run.waves[0]
            .turns
            .iter()
            .any(|t| t.actor == Target::Enemy(0))
    );
}

#[test]
fn dead_objective_clears_the_wave_and_the_next_one_starts_at_zero() {
    let allies = [fighter("Teshar", 0, 100)];
    let floor = floor(vec![
        vec![enemy("Dead", 0, 10)],
        vec![enemy("Kuhn", 10, 10)],
    ]);
    let plan = plan(
        vec![
            wave(1, true, Some(vec![turn(0, Some(1), 0)])),
            wave(2, false, Some(vec![turn(0, Some(1), 0)])),
        ],
        1,
    );
    let run = simulate(&plan, &allies, &floor, &no_skills());
    assert_eq!(run.waves[0].status, WaveStatus::Cleared);
    assert!(run.waves[0].turns.is_empty());
    // 7 × 100 = 700 par tick : la barre repart de 0 et atteint 10 000 au tick 15.
    assert_eq!(run.waves[1].turns[0].tick, 15);
    assert!(matches!(run.failure(), Some(Failure::Missing { .. })));
}

#[test]
fn cooldown_comes_back_after_the_right_number_of_turns() {
    let allies = [fighter("Teshar", 0, 100)];
    let floor = floor(vec![vec![enemy("A", 10, 1)]]);
    let seq = vec![
        turn(0, Some(2), 0),
        turn(0, Some(1), 0),
        turn(0, Some(1), 0),
        turn(0, Some(2), 0),
    ];
    let plan = plan(vec![wave(1, false, Some(seq))], 1);
    let run = simulate(&plan, &allies, &floor, &no_skills());
    assert!(matches!(run.failure(), Some(Failure::Missing { .. })));
    assert_eq!(run.waves[0].turns.len(), 4);
}

#[test]
fn cooldown_is_not_back_one_turn_early() {
    let allies = [fighter("Teshar", 0, 100)];
    let floor = floor(vec![vec![enemy("A", 10, 1)]]);
    // S2 (cooltime 3) au tour 1, encore interdit au tour 3, revenu au tour 4.
    let seq = vec![
        turn(0, Some(2), 0),
        turn(0, Some(1), 0),
        turn(0, Some(2), 0),
    ];
    let plan = plan(vec![wave(1, false, Some(seq))], 1);
    let run = simulate(&plan, &allies, &floor, &no_skills());
    assert_eq!(
        run.failure(),
        Some(&Failure::OnCooldown {
            actor: "Teshar".into(),
            slot: 2,
            ready_turn: 4
        })
    );
}

#[test]
fn slot_one_on_cooldown_and_exhausted_priorities_have_their_own_failures() {
    let mut teshar = fighter("Teshar", 0, 100);
    teshar.skills[0].0.cooltime = Some(2);
    let floor = floor(vec![vec![enemy("A", 10, 1)]]);
    let seq = vec![turn(0, None, 0), turn(0, None, 0)];
    let p = plan(vec![wave(1, false, Some(seq.clone()))], 1);
    let run = simulate(&p, &[teshar.clone()], &floor, &no_skills());
    assert!(matches!(
        run.failure(),
        Some(Failure::OnCooldown { slot: 1, .. })
    ));

    let mut p = plan(vec![wave(1, false, Some(seq))], 1);
    p.priorities[0] = vec![Priority {
        slot: 2,
        target: None,
        condition: None,
    }];
    let run = simulate(&p, &[teshar], &floor, &no_skills());
    let failure = run.failure().expect("failure");
    assert_eq!(failure.to_string(), "no priority applies for Teshar");
}

#[test]
fn run_stops_at_the_first_failed_wave() {
    let allies = [fighter("Teshar", 0, 100)];
    let floor = floor(vec![
        vec![enemy("A", 10, 1)],
        vec![enemy("B", 10, 1)],
        vec![enemy("C", 10, 1)],
    ]);
    let plan = plan(
        vec![
            wave(1, false, Some(vec![turn(0, Some(1), 0)])),
            wave(2, false, Some(vec![turn(0, Some(1), 0)])),
            wave(3, false, Some(vec![turn(0, Some(1), 0)])),
        ],
        1,
    );
    let run = simulate(&plan, &allies, &floor, &no_skills());
    assert_eq!(run.waves.len(), 1);
}

#[test]
fn wave_without_sequence_is_not_computed_and_the_next_one_plays() {
    let allies = [fighter("Teshar", 0, 100)];
    let floor = floor_of_three();
    // Vague 1 déjà gagnée (PV à 0), vague 2 sans séquence, vague 3 jouée.
    let mut floor = floor;
    floor.waves[0][0].hp = 0;
    let plan = plan(
        vec![
            wave(1, false, Some(vec![turn(0, Some(1), 0)])),
            wave(2, false, None),
            wave(3, false, Some(vec![turn(0, Some(1), 0)])),
        ],
        1,
    );
    let run = simulate(&plan, &allies, &floor, &no_skills());
    assert_eq!(run.waves[0].status, WaveStatus::Cleared);
    assert_eq!(run.waves[1].status, WaveStatus::NotComputed);
    assert!(run.waves[1].turns.is_empty());
    assert!(!run.waves[1].warnings.is_empty());
    assert_eq!(run.waves[2].turns.len(), 1);
    assert!(matches!(run.failure(), Some(Failure::Missing { .. })));
}

fn floor_of_three() -> Floor {
    floor(vec![
        vec![enemy("A", 10, 1)],
        vec![enemy("B", 10, 1)],
        vec![enemy("C", 10, 1)],
    ])
}

#[test]
fn priority_list_picks_the_first_available_entry() {
    let allies = [fighter("Teshar", 0, 100)];
    let floor = floor(vec![vec![enemy("Kuhn", 10, 1), enemy("Golem", 10, 1)]]);
    let mut plan = plan(
        vec![wave(
            1,
            false,
            Some(vec![turn(0, None, 0), turn(0, None, 0), turn(0, None, 0)]),
        )],
        1,
    );
    plan.priorities[0] = vec![
        Priority {
            slot: 2,
            target: Some(PriorityTarget::Enemy {
                name: "golem".into(),
                number: None,
            }),
            condition: None,
        },
        Priority {
            slot: 3,
            target: None,
            condition: None,
        },
        Priority {
            slot: 1,
            target: None,
            condition: Some(Condition::DefBreak),
        },
        Priority {
            slot: 1,
            target: None,
            condition: Some(Condition::NoDefBreak),
        },
    ];
    let run = simulate(&plan, &allies, &floor, &no_skills());
    let turns = &run.waves[0].turns;
    // S2 sur le Golem (cible de la priorité), puis S2 en cooldown : S3 absent, DEF↓ faux, S1.
    assert_eq!(
        (turns[0].slot, turns[0].target),
        (Some(2), Some(Target::Enemy(1)))
    );
    assert_eq!(
        (turns[1].slot, turns[1].target),
        (Some(1), Some(Target::Enemy(0)))
    );
    assert_eq!(turns[2].slot, Some(1));
}

#[test]
fn explicit_slot_the_monster_does_not_have_fails() {
    let allies = [fighter("Teshar", 0, 100)];
    let floor = floor(vec![vec![enemy("Kuhn", 10, 1)]]);
    let plan = plan(vec![wave(1, false, Some(vec![turn(0, Some(3), 0)]))], 1);
    let run = simulate(&plan, &allies, &floor, &no_skills());
    let failure = run.failure().expect("failure");
    assert_eq!(failure.to_string(), "Teshar has no skill S3");
}

#[test]
fn enemy_target_names_resolve_per_wave() {
    use swrayon::combat::resolve_enemy;
    let foes = ["Golem", "Kuhn", "golem"];
    let foes = || foes.iter().copied();
    assert_eq!(resolve_enemy(foes(), "Kuhn", None), Ok(Some(1)));
    assert_eq!(resolve_enemy(foes(), "Golem", Some(2)), Ok(Some(2)));
    assert_eq!(resolve_enemy(foes(), "Golem", Some(3)), Ok(None));
    assert_eq!(resolve_enemy(foes(), "Nobody", None), Ok(None));
    assert!(resolve_enemy(foes(), "Golem", None).is_err());
}

/// Un skill de dégâts : `mult` × ATK, deux montées « Damage +10 % » (donc ×1,2 au max).
fn striking(slot: i8, cooltime: Option<u8>, mult: f64, aoe: bool) -> Skill {
    let mut s = skill(slot, cooltime);
    s.multiplier_formula_raw = vec![vec![serde_json::json!("ATK"), "*".into(), mult.into()]];
    s.upgrades = (0..2)
        .map(|_| swrayon::skills::Upgrade {
            effect: "Damage +{0}%".into(),
            amount: 10.0,
        })
        .collect();
    s.aoe = aoe;
    s
}

fn hitter(element: &str, crit_rate: f64, skills: Vec<Skill>) -> Fighter {
    Fighter {
        element: element.into(),
        crit_rate,
        crit_dmg: 80.0,
        atk: 2_000,
        skills: skills.into_iter().map(|s| (s, 1)).collect(),
        ..fighter("Teshar", 0, 100)
    }
}

fn foe(name: &str, element: &str, hp: u32, def: u32) -> Enemy {
    Enemy {
        element: element.into(),
        def,
        ..enemy(name, hp, 1)
    }
}

/// Dégâts d'un coup non critique à la main : 3 × ATK 2 000 × (1 + 0,2 de montées) × 1000 /
/// (1142 + 3,572 × DEF) × variance (ALLY_VARIANCE).
fn by_hand(def: f64) -> f64 {
    3.0 * 2_000.0 * 1.2 * 1000.0 / (1142.0 + 3.572 * def) * ALLY_VARIANCE
}

/// Le même coup critique, CD 80 : le terme de crit vaut 1 + 0,2 + 0,8 = 2,0 (montées additives).
fn by_hand_crit(def: f64) -> f64 {
    by_hand(def) * 2.0 / 1.2
}

/// Teshar S1 « Arcane Blast » : ATK × 4,2, une frappe, trois montées « Damage +10 % ».
fn arcane_blast() -> Skill {
    let mut s = skill(1, None);
    s.name = "Arcane Blast".into();
    s.multiplier_formula_raw = vec![vec![serde_json::json!("ATK"), "*".into(), 4.2.into()]];
    s.upgrades = (0..6)
        .map(|i| swrayon::skills::Upgrade {
            effect: if i % 2 == 0 {
                "Damage +{0}%"
            } else {
                "Effect Rate +{0}%"
            }
            .into(),
            amount: 10.0,
        })
        .collect();
    s
}

#[test]
fn a_hit_matches_the_hand_computation() {
    // Teshar (Vent) sur le Golem de GB12 (vague 1) : Vent > Eau, CR 15 + 15 = 30, pas de crit.
    let dungeons = Dungeons::bundled();
    let floor = dungeons.floor("Giant's Keep B12").expect("GB12").clone();
    let golem = floor.waves[0]
        .iter()
        .position(|e| e.name == "Golem")
        .expect("golem");
    let (def, hp) = (floor.waves[0][golem].def, floor.waves[0][golem].hp);
    assert_eq!(floor.waves[0][golem].element, "Water");
    let mut teshar = hitter("Wind", 15.0, vec![arcane_blast()]);
    teshar.speed = 1_000;
    let p = plan(
        vec![WavePlan {
            objective: vec![golem],
            ..wave(1, false, Some(vec![turn(0, Some(1), golem)]))
        }],
        1,
    );
    let run = simulate(&p, &[teshar], &floor, &no_skills());
    let hit = &run.waves[0].turns[0].hits[0];
    // 2 000 ATK × 4,2 × (1 + 3 × 10 %) × 1000 / (1142 + 3,572 × DEF) × variance (ALLY_VARIANCE).
    let expected = (2_000.0 * 4.2 * 1.3 * 1000.0 / (1142.0 + 3.572 * f64::from(def))
        * ALLY_VARIANCE)
        .floor() as u32;
    assert_eq!(hit.damage, expected);
    assert!(!hit.crit && !hit.glancing);
    assert_eq!(hit.crit_rate, 30.0);
    assert_eq!(hit.hp_left, hp - expected);
    assert!(hit.alert.as_deref().is_some_and(|a| a.contains("30")));
    assert_eq!(run.waves[0].turns[0].enemies_hp[golem], hp - expected);
}

#[test]
fn an_aoe_skill_aimed_at_an_ally_hits_nobody() {
    let allies = [
        hitter("Wind", 15.0, vec![striking(1, None, 3.0, true)]),
        fighter("Healer", 1, 50),
    ];
    let floor = floor(vec![vec![foe("Golem", "Wind", 1_000, 0)]]);
    let ally_target = PlannedTurn {
        actor: 0,
        slot: Some(1),
        target: Target::Ally(1),
        hp: None,
        no_kill: false,
        with: None,
    };
    let p = plan(vec![wave(1, false, Some(vec![ally_target]))], 2);
    let run = simulate(&p, &allies, &floor, &no_skills());
    let first = &run.waves[0].turns[0];
    assert!(first.hits.is_empty());
    assert_eq!(first.enemies_hp, vec![1_000]);
}

#[test]
fn crit_needs_the_cap_without_element_advantage() {
    let floor = floor(vec![vec![foe("Golem", "Wind", 100_000, 800)]]);
    let p = plan(vec![wave(1, false, Some(vec![turn(0, Some(1), 0)]))], 1);
    let hit_of = |cr| {
        let allies = [hitter("Wind", cr, vec![striking(1, None, 3.0, false)])];
        let run = simulate(&p, &allies, &floor, &no_skills());
        run.waves[0].turns[0].hits[0].clone()
    };
    let low = hit_of(99.0);
    assert!(!low.crit && low.alert.is_some());
    assert_eq!(low.damage, by_hand(800.0).floor() as u32);
    let capped = hit_of(100.0);
    assert!(capped.crit && capped.alert.is_none());
    assert_eq!(capped.damage, by_hand_crit(800.0).floor() as u32);
}

#[test]
fn aoe_computes_each_target_on_its_own() {
    // Vent : avantage sur Eau (105 : crit), désavantage contre Feu (75 : pas de crit, écrasé).
    let allies = [hitter("Wind", 90.0, vec![striking(1, None, 3.0, true)])];
    let floor = floor(vec![vec![
        foe("Water golem", "Water", 100_000, 800),
        foe("Fire golem", "Fire", 100_000, 400),
        foe("Dead", "Water", 0, 0),
    ]]);
    let p = plan(vec![wave(1, false, Some(vec![turn(0, Some(1), 0)]))], 1);
    let run = simulate(&p, &allies, &floor, &no_skills());
    let hits = &run.waves[0].turns[0].hits;
    assert_eq!(hits.len(), 2);
    assert!(hits[0].crit && !hits[0].glancing && hits[0].crit_rate == 105.0);
    assert_eq!(hits[0].damage, by_hand_crit(800.0).floor() as u32);
    assert!(!hits[1].crit && hits[1].glancing && hits[1].crit_rate == 75.0);
    assert_eq!(hits[1].damage, (by_hand(400.0) * 0.7).floor() as u32);
    assert_eq!(hits[1].target, Target::Enemy(1));
}

#[test]
fn light_and_dark_favour_each_other_without_glancing() {
    let allies = [hitter("Light", 90.0, vec![striking(1, None, 3.0, false)])];
    let dark = floor(vec![vec![foe("Golem", "Dark", 100_000, 0)]]);
    let p = plan(vec![wave(1, false, Some(vec![turn(0, Some(1), 0)]))], 1);
    let run = simulate(&p, &allies, &dark, &no_skills());
    let hit = &run.waves[0].turns[0].hits[0];
    assert!(hit.crit && !hit.glancing);
    let pure = foe("Golem", "Pure", 100_000, 0);
    let run = simulate(&p, &allies, &floor(vec![vec![pure]]), &no_skills());
    assert_eq!(run.waves[0].turns[0].hits[0].crit_rate, 90.0);
}

#[test]
fn missing_reports_the_remaining_hp() {
    let allies = [hitter("Wind", 15.0, vec![striking(1, None, 3.0, false)])];
    let floor = floor(vec![vec![foe("Golem", "Wind", 100_000, 800)]]);
    let p = plan(vec![wave(1, false, Some(vec![turn(0, Some(1), 0)]))], 1);
    let run = simulate(&p, &allies, &floor, &no_skills());
    let left = 100_000 - by_hand(800.0).floor() as u32;
    assert_eq!(
        run.failure(),
        Some(&Failure::Missing {
            remaining: vec![("Golem".into(), left)]
        })
    );
}

#[test]
fn a_kill_before_the_enemy_turn_clears_a_one_shot_wave() {
    let allies = [hitter("Wind", 15.0, vec![striking(1, None, 3.0, false)])];
    let floor = floor(vec![vec![foe("Golem", "Wind", 1_000, 0)]]);
    let p = plan(vec![wave(1, true, Some(vec![turn(0, Some(1), 0)]))], 1);
    let run = simulate(&p, &allies, &floor, &no_skills());
    assert_eq!(run.waves[0].status, WaveStatus::Cleared);
    assert_eq!(run.waves[0].turns[0].hits[0].hp_left, 0);
}

fn killer() -> Fighter {
    hitter(
        "Wind",
        15.0,
        vec![
            striking(1, None, 3.0, false),
            striking(2, Some(3), 3.0, false),
        ],
    )
}

#[test]
fn cooldown_carries_over_to_the_next_wave() {
    let floor = floor(vec![
        vec![foe("A", "Wind", 10, 0)],
        vec![foe("B", "Wind", 10, 0)],
    ]);
    let seq = || Some(vec![turn(0, Some(2), 0)]);
    let p = plan(vec![wave(1, false, seq()), wave(2, false, seq())], 1);
    let run = simulate(&p, &[killer()], &floor, &no_skills());
    assert_eq!(run.waves[0].status, WaveStatus::Cleared);
    // S2 joué au tour 1 (cooltime 3) : de retour au tour 4, moins 1 au changement de salle ;
    // la vague 2 est son tour 2.
    assert_eq!(
        run.failure(),
        Some(&Failure::OnCooldown {
            actor: "Teshar".into(),
            slot: 2,
            ready_turn: 3
        })
    );
}

#[test]
fn each_room_change_takes_one_turn_off_the_cooldowns() {
    let floor = floor(vec![
        vec![foe("A", "Wind", 10, 0)],
        vec![foe("B", "Wind", 10, 0)],
        vec![foe("C", "Wind", 10, 0)],
    ]);
    // S2 (cooltime 3) au tour 1, S1 au tour 2, S2 au tour 3 : sans les deux changements de salle,
    // il ne reviendrait qu'au tour 4.
    let p = plan(
        vec![
            wave(1, false, Some(vec![turn(0, Some(2), 0)])),
            wave(2, false, Some(vec![turn(0, Some(1), 0)])),
            wave(3, false, Some(vec![turn(0, Some(2), 0)])),
        ],
        1,
    );
    let run = simulate(&p, &[killer()], &floor, &no_skills());
    assert!(run.failure().is_none(), "{:?}", run.failure());
    assert_eq!(run.waves[2].status, WaveStatus::Cleared);
}

#[test]
fn a_not_computed_wave_resets_the_cooldowns() {
    let floor = floor(vec![
        vec![foe("A", "Wind", 10, 0)],
        vec![foe("B", "Wind", 10, 0)],
        vec![foe("C", "Wind", 10, 0)],
    ]);
    let seq = || Some(vec![turn(0, Some(2), 0)]);
    let p = plan(
        vec![
            wave(1, false, seq()),
            wave(2, false, None),
            wave(3, false, seq()),
        ],
        1,
    );
    let run = simulate(&p, &[killer()], &floor, &no_skills());
    assert_eq!(run.waves[1].status, WaveStatus::NotComputed);
    assert_eq!(run.waves[2].status, WaveStatus::Cleared);
    assert!(run.failure().is_none());
}

// ---- Effets et passifs (tâche 6) ----

use swrayon::combat::{ActiveEffect, EffectKind};
use swrayon::config::Boost;

/// Un skill du cache `data/skills.json` (forme à plat), copié à la main.
fn cached(json: serde_json::Value) -> Skill {
    serde_json::from_value(json).expect("skill JSON")
}

/// Prilea S3 : DEF↓ 2 tours sur la cible (formule et cooldown d'un skill du cache).
fn prilea_s3() -> Skill {
    cached(serde_json::json!({
        "com2us_id": 10312, "name": "Wave Harpoon", "slot": 3, "passive": false, "hits": 3,
        "multiplier_formula": "2.5*{ATK}", "multiplier_formula_raw": [["ATK", "*", 2.5]],
        "upgrades": [], "id": 1, "cooltime": 4, "aoe": false,
        "effects": [{"name": "Decrease DEF", "chance": 75.0, "quantity": 2.0,
            "single_target": true, "aoe": false, "self_effect": false, "all": false,
            "on_death": false, "note": ""}]
    }))
}

/// Teon et Konamiya S2 *Resurge* : barre à 100 % (`all`) et ATK↑ 1 tour sur un allié.
fn resurge() -> Skill {
    cached(serde_json::json!({
        "com2us_id": 1906, "name": "Resurge", "slot": 2, "passive": false, "hits": 0,
        "multiplier_formula": "", "multiplier_formula_raw": [],
        "upgrades": [], "id": 81, "cooltime": 4, "aoe": false,
        "effects": [
            {"name": "Increase ATB", "chance": 0.0, "quantity": 0.0, "single_target": true,
             "aoe": false, "self_effect": false, "all": true, "on_death": false, "note": ""},
            {"name": "Increase ATK", "chance": 0.0, "quantity": 1.0, "single_target": true,
             "aoe": false, "self_effect": false, "all": false, "on_death": false, "note": ""}
        ]
    }))
}

/// Teshar S3 *Tempest (Passive)*, celui des deux du cache qui a la formule 3,7 × ATK.
fn tempest() -> Skill {
    cached(serde_json::json!({
        "com2us_id": 3218, "name": "Tempest (Passive)", "slot": 3, "passive": false, "hits": 1,
        "multiplier_formula": "3.7*{ATK}", "multiplier_formula_raw": [["ATK", "*", 3.7]],
        "upgrades": [
            {"effect": "Damage +{0}%", "amount": 10.0}, {"effect": "Damage +{0}%", "amount": 10.0},
            {"effect": "Damage +{0}%", "amount": 10.0},
            {"effect": "Cooltime Turn -{0}", "amount": 1.0}
        ],
        "id": 2982, "cooltime": 4, "aoe": true,
        "effects": [{"name": "Reduce Cooltime", "chance": 0.0, "quantity": 0.0,
            "single_target": false, "aoe": false, "self_effect": true, "all": true,
            "on_death": true, "note": ""}]
    }))
}

fn gb12_team() -> Vec<Fighter> {
    let mut prilea = fighter("Prilea", 0, 205);
    prilea.skills = vec![(skill(1, None), 1), (prilea_s3(), 1)];
    let mut teshar = fighter("Teshar", 1, 179);
    teshar.element = "Wind".into();
    teshar.crit_rate = 85.0;
    teshar.crit_dmg = 100.0;
    teshar.atk = 3_000;
    teshar.skills = vec![(arcane_blast(), 1), (tempest(), 1)];
    let mut teon = fighter("Teon", 2, 171);
    teon.skills = vec![(skill(1, None), 1), (resurge(), 1)];
    vec![prilea, teshar, teon]
}

/// Vague 2 de GB12 : (Golem, Kuhn, Golem), l'objectif est Kuhn (indice 1).
fn gb12_wave_2() -> (Floor, WavePlan) {
    let dungeons = Dungeons::bundled();
    let floor = dungeons.floor("Giant's Keep B12").expect("GB12").clone();
    let mut w = wave(
        2,
        false,
        Some(vec![
            turn(0, Some(3), 1),
            turn(1, Some(1), 1),
            turn(2, Some(2), 1),
            turn(1, Some(1), 1),
        ]),
    );
    w.objective = vec![1];
    // Teon cible Teshar, pas un ennemi.
    if let Some(seq) = &mut w.sequence {
        seq[2].target = Target::Ally(1);
    }
    (floor, w)
}

#[test]
fn gb12_wave_2_def_break_tempest_and_atk_up() {
    let (floor, w) = gb12_wave_2();
    let run = simulate(&plan(vec![w], 3), &gb12_team(), &floor, &no_skills());
    let turns = &run.waves[0].turns;
    let mine: Vec<&swrayon::combat::TurnLog> = turns
        .iter()
        .filter(|t| matches!(t.actor, Target::Ally(_)))
        .collect();
    assert_eq!(mine.len(), 4);
    let names: Vec<&str> = mine.iter().map(|t| t.actor_name.as_str()).collect();
    assert_eq!(names, ["Prilea", "Teshar", "Teon", "Teshar"]);

    // Prilea pose DEF↓ sur Kuhn pour 2 tours, et il reste actif.
    let kuhn = Target::Enemy(1);
    let def_break = ActiveEffect {
        holder: kuhn,
        kind: EffectKind::DefBreak,
        turns: 2,
    };
    assert_eq!(mine[0].applied, vec![def_break.clone()]);
    assert!(mine[0].active.contains(&def_break));
    assert!(mine[1].active.contains(&def_break));

    // Tempest part après le premier coup de Teshar, sur les trois ennemis ; le deuxième tour
    // (cooldown 4) n'en a pas.
    let passive = mine[1]
        .passive
        .as_ref()
        .expect("Tempest after the first hit");
    assert_eq!(passive.skill, "Tempest (Passive)");
    assert_eq!(passive.hits.len(), 3);
    assert!(mine[3].passive.is_none());

    // Teon : barre de Teshar +100 %, ATK↑ 1 tour sur lui, qui disparaît après son tour.
    assert_eq!(mine[2].atb.len(), 1);
    assert_eq!(
        (mine[2].atb[0].holder, mine[2].atb[0].percent),
        (Target::Ally(1), 100)
    );
    let atk_up = ActiveEffect {
        holder: Target::Ally(1),
        kind: EffectKind::AtkUp,
        turns: 1,
    };
    assert!(mine[2].active.contains(&atk_up));
    assert!(mine[3].active.iter().all(|e| e.kind != EffectKind::AtkUp));

    // Teshar rejoue tout de suite, ATK × 1,5 : ses dégâts sur Kuhn × 1,5 (formule en ATK seule).
    assert_eq!(mine[3].tick, mine[2].tick + 1);
    let before = f64::from(mine[1].hits[0].damage);
    let after = f64::from(mine[3].hits[0].damage);
    assert!((after / before - 1.5).abs() < 0.001, "{before} -> {after}");
    // Et DEF↓ comptait bien : sans, le coup serait plus faible.
    let k = &floor.waves[1][1];
    let plain =
        4.2 * 1.2 * 3_000.0 * 2.0 * ALLY_VARIANCE * 1_000.0 / (1_140.0 + 3.5 * f64::from(k.def));
    assert!(before > plain * 1.5, "{before} vs {plain}");
}

#[test]
fn turn_order_with_a_boost_matches_turns_simulate() {
    let (floor, w) = gb12_wave_2();
    let allies = gb12_team();
    let run = simulate(&plan(vec![w], 3), &allies, &floor, &no_skills());
    let team = Team {
        name: "gb12".into(),
        members: vec![1, 2, 3],
        preset: true,
        opens: 0,
        enemies: vec![169, 164, 169],
        boosts: vec![Boost {
            booster: 3,
            target: Some(2),
        }],
    };
    let speeds: Vec<(String, u32)> = allies.iter().map(|a| (a.name.clone(), a.speed)).collect();
    let order = turns::simulate(&team, &speeds);
    let played: Vec<(u32, String)> = run.waves[0]
        .turns
        .iter()
        .filter(|t| matches!(t.actor, Target::Ally(_)))
        .map(|t| (t.tick, t.actor_name.clone()))
        .collect();
    assert_eq!(played, order.turns);
}

#[test]
fn priority_def_break_reads_the_effect_on_the_target() {
    let (floor, mut w) = gb12_wave_2();
    // Prilea joue deux fois d'affilée (vitesse énorme) : S3 tant que Kuhn n'a pas DEF↓.
    w.sequence = Some(vec![turn(0, None, 1), turn(0, None, 1)]);
    let mut team = gb12_team();
    team[0].speed = 400;
    team[0].skills[1].0.cooltime = None;
    let mut p = plan(vec![w], 3);
    p.priorities[0] = vec![
        Priority {
            slot: 3,
            target: None,
            condition: Some(Condition::NoDefBreak),
        },
        Priority {
            slot: 1,
            target: None,
            condition: None,
        },
    ];
    let run = simulate(&p, &team, &floor, &no_skills());
    let slots: Vec<Option<u8>> = run.waves[0].turns.iter().map(|t| t.slot).collect();
    assert_eq!(&slots[..2], [Some(3), Some(1)]);
}

#[test]
fn a_passive_is_never_an_active_skill() {
    let (floor, mut w) = gb12_wave_2();
    w.sequence = Some(vec![turn(1, Some(3), 1)]);
    let mut team = gb12_team();
    team[1].speed = 400;
    let run = simulate(&plan(vec![w], 3), &team, &floor, &no_skills());
    // Teshar n'a qu'un S3 passif (flag SWARFARM faux compris) : il n'a pas de S3 actif.
    assert!(matches!(
        run.failure(),
        Some(Failure::NoSkill { slot: 3, .. })
    ));
}

fn luna_s3() -> Skill {
    cached(serde_json::json!({
        "com2us_id": 1, "name": "Dark Force", "slot": 3, "passive": false, "hits": 1,
        "multiplier_formula": "2.0*{ATK}", "multiplier_formula_raw": [["ATK", "*", 2.0]],
        "upgrades": [], "id": 1, "cooltime": 5, "aoe": false,
        "effects": [
            {"name": "Decrease ATB", "chance": 100.0, "quantity": 50.0, "single_target": true,
             "aoe": false, "self_effect": false, "all": false, "on_death": false, "note": ""},
            {"name": "Increase ATB", "chance": 0.0, "quantity": 100.0, "single_target": false,
             "aoe": false, "self_effect": true, "all": false, "on_death": false,
             "note": "If at full HP"}
        ]
    }))
}

fn luna_run(hp: u32) -> swrayon::combat::WaveRun {
    let mut luna = fighter("Luna", 0, 170);
    luna.hp = hp;
    luna.skills = vec![(skill(1, None), 1), (luna_s3(), 1)];
    let floor = floor(vec![vec![enemy("Golem", 1_000_000, 100)]]);
    let w = wave(
        1,
        false,
        Some(vec![turn(0, Some(3), 0), turn(0, Some(1), 0)]),
    );
    simulate(&plan(vec![w], 1), &[luna], &floor, &no_skills())
        .waves
        .remove(0)
}

#[test]
fn luna_s3_boosts_herself_only_at_full_hp() {
    let full = luna_run(10_000);
    let first = &full.turns[0];
    let percents: Vec<(Target, u32)> = first.atb.iter().map(|a| (a.holder, a.percent)).collect();
    assert_eq!(percents, vec![(Target::Ally(0), 100)]);
    // Elle rejoue au tick suivant.
    assert_eq!(full.turns[1].tick, first.tick + 1);

    let hurt = luna_run(9_000);
    let percents: Vec<(Target, u32)> = hurt.turns[0]
        .atb
        .iter()
        .map(|a| (a.holder, a.percent))
        .collect();
    assert_eq!(percents, Vec::<(Target, u32)>::new());
    assert!(hurt.turns[1].tick > hurt.turns[0].tick + 1);
}

fn with_effects(effects: serde_json::Value) -> Skill {
    cached(serde_json::json!({
        "com2us_id": 2, "name": "Odd", "slot": 1, "passive": false, "hits": 1,
        "multiplier_formula": "", "multiplier_formula_raw": [], "upgrades": [],
        "id": 2, "cooltime": null, "aoe": false, "effects": effects
    }))
}

fn effect(name: &str, note: &str) -> serde_json::Value {
    serde_json::json!({"name": name, "chance": 100.0, "quantity": 1.0, "single_target": true,
        "aoe": false, "self_effect": false, "all": false, "on_death": false, "note": note})
}

#[test]
fn unknown_effects_warn_and_silent_ones_do_not() {
    let mut a = fighter("Odd", 0, 100);
    a.skills = vec![(
        with_effects(serde_json::json!([
            effect("Absorb ATB", ""),
            effect("Stun", ""),
            effect("Heal", ""),
            effect("Cleanse", ""),
            effect("Decrease DEF", "when it rains"),
        ])),
        1,
    )];
    let floor = floor(vec![vec![enemy("Golem", 1_000, 1)]]);
    let w = wave(1, false, Some(vec![turn(0, Some(1), 0)]));
    let run = simulate(&plan(vec![w], 1), &[a], &floor, &no_skills());
    let log = &run.waves[0].turns[0];
    assert_eq!(
        log.warnings,
        vec![
            "unhandled effect: Absorb ATB".to_string(),
            "unknown condition \"when it rains\" on Decrease DEF: effect not applied".to_string(),
        ]
    );
    assert!(log.applied.is_empty());
}

#[test]
fn ignore_def_treats_the_target_def_as_zero() {
    let strike = |effects: serde_json::Value| {
        let mut s = striking(1, None, 3.0, false);
        s.effects = serde_json::from_value(effects).expect("effects");
        let allies = [hitter("Wind", 15.0, vec![s])];
        let floor = floor(vec![vec![foe("Golem", "Wind", 1_000_000, 1_500)]]);
        let w = wave(1, false, Some(vec![turn(0, Some(1), 0)]));
        let run = simulate(&plan(vec![w], 1), &allies, &floor, &no_skills());
        run.waves[0].turns[0].hits[0].damage
    };
    assert_eq!(
        strike(serde_json::json!([])),
        by_hand(1_500.0).floor() as u32
    );
    let ignoring = strike(serde_json::json!([effect("Ignore DEF", "")]));
    assert_eq!(ignoring, by_hand(0.0).floor() as u32);
}

#[test]
fn brand_adds_25_percent_and_def_break_cuts_70_percent_of_the_def() {
    let hit = |effects: serde_json::Value| {
        let mut setter = skill(2, None);
        setter.effects = serde_json::from_value(effects).expect("effects");
        let allies = [
            hitter("Wind", 15.0, vec![setter]),
            hitter("Wind", 15.0, vec![striking(1, None, 3.0, false)]),
        ];
        let floor = floor(vec![vec![foe("Golem", "Wind", 1_000_000, 1_500)]]);
        let mut a = allies.to_vec();
        a[0].speed = 200;
        a[1].speed = 100;
        let w = wave(
            1,
            false,
            Some(vec![turn(0, Some(2), 0), turn(1, Some(1), 0)]),
        );
        let run = simulate(&plan(vec![w], 2), &a, &floor, &no_skills());
        run.waves[0].turns[1].hits[0].damage
    };
    let base = hit(serde_json::json!([]));
    let brand = hit(serde_json::json!([serde_json::json!({
        "name": "Brand", "chance": 100.0, "quantity": 2.0, "single_target": true, "aoe": false,
        "self_effect": false, "all": false, "on_death": false, "note": ""})]));
    assert_eq!(brand, (f64::from(base) * 1.25).floor() as u32);
    let broken = hit(serde_json::json!([effect("Decrease DEF", "")]));
    assert_eq!(broken, by_hand(450.0).floor() as u32);
}

#[test]
fn increase_atb_uses_the_quantity_even_with_all() {
    let eff = |all: bool, quantity: f64| {
        serde_json::json!([{"name": "Increase ATB", "chance": 0.0, "quantity": quantity,
            "single_target": false, "aoe": true, "self_effect": false, "all": all,
            "on_death": false, "note": ""}])
    };
    let atb = |all: bool, quantity: f64| {
        let mut a = fighter("A", 0, 100);
        a.skills = vec![(with_effects(eff(all, quantity)), 1)];
        let b = fighter("B", 1, 50);
        let floor = floor(vec![vec![enemy("Golem", 1_000, 1)]]);
        let w = wave(1, false, Some(vec![turn(0, Some(1), 0)]));
        let run = simulate(&plan(vec![w], 2), &[a, b], &floor, &no_skills());
        run.waves[0].turns[0]
            .atb
            .iter()
            .map(|c| c.percent)
            .collect::<Vec<_>>()
    };
    assert_eq!(atb(true, 20.0), vec![20, 20]);
    assert_eq!(atb(true, 0.0), vec![100, 100]);
    assert_eq!(atb(false, 15.0), vec![15, 15]);
}

#[test]
fn a_buff_aimed_at_an_enemy_warns() {
    let mut a = fighter("A", 0, 100);
    a.skills = vec![(
        with_effects(serde_json::json!([effect("Increase ATK", "")])),
        1,
    )];
    let floor = floor(vec![vec![enemy("Golem", 1_000, 1)]]);
    let w = wave(1, false, Some(vec![turn(0, Some(1), 0)]));
    let run = simulate(&plan(vec![w], 1), &[a], &floor, &no_skills());
    let log = &run.waves[0].turns[0];
    assert_eq!(
        log.warnings,
        vec!["ATK↑: no valid holder (targets an ally)".to_string()]
    );
    assert!(log.applied.is_empty());
}

#[test]
fn a_longer_effect_already_there_is_the_one_reported() {
    let mut a = fighter("A", 0, 100);
    let mut long = effect("Decrease DEF", "");
    long["quantity"] = 3.0.into();
    let short = effect("Decrease DEF", "");
    let mut s2 = with_effects(serde_json::json!([long]));
    s2.slot = 2;
    a.skills = vec![(with_effects(serde_json::json!([short])), 1), (s2, 1)];
    a.speed = 400;
    let floor = floor(vec![vec![enemy("Golem", 1_000, 1)]]);
    let w = wave(
        1,
        false,
        Some(vec![turn(0, Some(2), 0), turn(0, Some(1), 0)]),
    );
    let run = simulate(&plan(vec![w], 1), &[a], &floor, &no_skills());
    let turns = &run.waves[0].turns;
    assert_eq!(turns[0].applied[0].turns, 3);
    assert_eq!(turns[1].applied[0].turns, 3);
}

fn tempest_team(passive: Skill) -> Vec<Fighter> {
    let mut t = gb12_team().remove(1);
    t.speed = 100;
    t.skills = vec![(arcane_blast(), 1), (passive, 1)];
    vec![t]
}

fn tempest_floor() -> Floor {
    floor(vec![vec![
        foe("Golem", "Water", 10, 0),
        foe("Boss", "Water", 10_000_000, 1_000),
    ]])
}

fn tempest_plan() -> CombatPlan {
    let mut w = wave(
        1,
        false,
        Some(vec![turn(0, Some(1), 0), turn(0, Some(1), 1)]),
    );
    w.objective = vec![1];
    plan(vec![w], 1)
}

#[test]
fn tempest_comes_back_when_an_enemy_dies_despite_its_cooldown() {
    let run = simulate(
        &tempest_plan(),
        &tempest_team(tempest()),
        &tempest_floor(),
        &no_skills(),
    );
    let mine: Vec<_> = run.waves[0]
        .turns
        .iter()
        .filter(|t| matches!(t.actor, Target::Ally(_)))
        .collect();
    assert!(mine[0].passive.is_some());
    assert!(
        mine[1].passive.is_some(),
        "reset by the kill, not on cooldown"
    );
}

#[test]
fn tempest_without_a_formula_falls_back_to_3_7_atk() {
    let mut empty = tempest();
    empty.com2us_id = 3213;
    empty.passive = true;
    empty.multiplier_formula.clear();
    empty.multiplier_formula_raw.clear();
    let damage = |s: Skill| {
        let run = simulate(
            &tempest_plan(),
            &tempest_team(s),
            &tempest_floor(),
            &no_skills(),
        );
        run.waves[0].turns[0]
            .passive
            .as_ref()
            .expect("Tempest fires")
            .hits
            .iter()
            .map(|h| h.damage)
            .collect::<Vec<_>>()
    };
    let full = damage(tempest());
    assert!(!full.is_empty() && full[0] > 0);
    assert_eq!(damage(empty), full);
}

/// Les trois skills de Kuhn et des Golems de GB12 (cache `data/skills.json`) : *Impact* (S1),
/// *Frost Blow* (S2, AoE, cooldown 4) et le passif *Barrier*.
fn kuhn_skills() -> Skills {
    let formula = serde_json::json!([["ATK", "*", 1.8], ["+"], ["DEF", "*", 2.5]]);
    let one = |id: u32, name: &str, slot: i8, passive: bool, cooltime: Option<u8>, aoe: bool| {
        cached(serde_json::json!({
            "com2us_id": id, "name": name, "slot": slot, "passive": passive,
            "hits": if passive { 0 } else { 1 },
            "multiplier_formula": if passive { "" } else { "1.8*{ATK} + 2.5*{DEF}" },
            "multiplier_formula_raw": if passive { serde_json::json!([]) } else { formula.clone() },
            "upgrades": [{"effect": "Damage +{0}%", "amount": 10.0}], "id": id,
            "cooltime": cooltime, "aoe": aoe, "effects": []
        }))
    };
    Skills(vec![
        one(2401, "Impact", 1, false, None, false),
        one(2406, "Frost Blow", 2, false, Some(4), true),
        one(2411, "Barrier (Passive)", 3, true, None, false),
    ])
}

/// Une équipe lente (elle joue après les ennemis de GB12) : Luna (0) et l'encaisseur (1).
fn slow_team(tank_hp: u32) -> Vec<Fighter> {
    let mut luna = fighter("Luna", 0, 20);
    luna.hp = 1_000_000;
    luna.max_hp = 1_000_000;
    luna.def = 1_000;
    let mut tank = fighter("Tank", 1, 20);
    tank.hp = tank_hp;
    tank.max_hp = tank_hp;
    tank.def = 1_000;
    vec![luna, tank]
}

fn boss_wave() -> (Floor, WavePlan) {
    let floor = Dungeons::bundled()
        .floor("Giant's Keep B12")
        .expect("GB12")
        .clone();
    let mut w = wave(2, false, Some(vec![turn(0, Some(1), 1)]));
    w.objective = vec![1];
    (floor, w)
}

fn kuhn_turns(run: &swrayon::combat::WaveRun) -> Vec<&swrayon::combat::TurnLog> {
    run.turns
        .iter()
        .filter(|t| t.actor == Target::Enemy(1))
        .collect()
}

#[test]
fn the_gb12_boss_hits_the_tank_by_hand_computed_damage() {
    let (floor, w) = boss_wave();
    let mut p = plan(vec![w], 2);
    p.tank = Some(1);
    let run = simulate(&p, &slow_team(1_000_000), &floor, &kuhn_skills());
    let kuhn = kuhn_turns(&run.waves[0]);
    // Tour 1 : Frost Blow (S2, plus haut slot prêt), AoE. (1,8 × 9 394 + 2,5 × 2 549) × 1000 /
    // (1142 + 3,572 × 1000) × 1,028 × (1 + 0,50 + 0,15) = 8 377 sur chacun.
    assert_eq!(kuhn[0].slot, Some(2));
    let all: Vec<(Target, u32)> = kuhn[0].hits.iter().map(|h| (h.target, h.damage)).collect();
    assert_eq!(all, [(Target::Ally(0), 8_377), (Target::Ally(1), 8_377)]);
    assert!(
        kuhn[0]
            .hits
            .iter()
            .all(|h| h.crit && !h.glancing && h.alert.is_none())
    );
    // Tour 2 : Frost Blow en cooldown, Impact sur l'encaisseur seul, même formule.
    assert_eq!(kuhn[1].slot, Some(1));
    let hits: Vec<(Target, u32)> = kuhn[1].hits.iter().map(|h| (h.target, h.damage)).collect();
    assert_eq!(hits, [(Target::Ally(1), 8_377)]);
    // Les Golems jouent aussi (ATK 3 454, DEF 1 912) : 3 957 sur l'encaisseur
    // (4 020 × (1140 + 3,5 × 1000) / (1142 + 3,572 × 1000)).
    let golem = run.waves[0]
        .turns
        .iter()
        .find(|t| t.actor == Target::Enemy(0))
        .expect("a Golem plays");
    assert_eq!(golem.hits[0].damage, 3_957);
    // Le passif Barrier n'est pas joué : un avertissement pour la vague.
    assert!(
        run.waves[0]
            .warnings
            .iter()
            .any(|w| w.contains("passives are not modeled"))
    );
}

#[test]
fn without_a_tank_a_single_target_hit_goes_to_the_first_living_ally() {
    let (floor, w) = boss_wave();
    let run = simulate(
        &plan(vec![w], 2),
        &slow_team(1_000_000),
        &floor,
        &kuhn_skills(),
    );
    let kuhn = kuhn_turns(&run.waves[0]);
    assert_eq!(kuhn[1].target, Some(Target::Ally(0)));
    assert_eq!(kuhn[1].hits[0].target, Target::Ally(0));
}

#[test]
fn a_fragile_tank_dies_and_the_run_stops() {
    let (floor, mut w) = boss_wave();
    w.sequence = Some(vec![turn(0, Some(1), 1), turn(0, Some(1), 1)]);
    let mut p = plan(vec![w, wave(3, true, None)], 2);
    p.tank = Some(1);
    let run = simulate(&p, &slow_team(3_000), &floor, &kuhn_skills());
    assert_eq!(
        run.failure(),
        Some(&Failure::AllyDied {
            ally: "Tank".into()
        })
    );
    assert_eq!(
        run.failure().map(ToString::to_string).as_deref(),
        Some("Tank died")
    );
    assert_eq!(run.waves.len(), 1, "the run stops at the failed wave");
    let last = run.waves[0].turns.last().expect("turns");
    assert_eq!(last.allies_hp[1], 0);
}

#[test]
fn a_one_shot_wave_keeps_its_enemies_from_hitting() {
    let (floor, mut w) = boss_wave();
    w.one_shot = true;
    let run = simulate(&plan(vec![w], 2), &slow_team(3_000), &floor, &kuhn_skills());
    assert!(matches!(run.failure(), Some(Failure::Cut { .. })));
    assert!(run.waves[0].turns.iter().all(|t| t.hits.is_empty()));
}

/// Un ennemi sans skill du cache n'attaque pas ; un skill avec DEF↓ affaiblit l'allié touché.
#[test]
fn a_skillless_enemy_warns_and_a_def_break_lowers_the_ally_def() {
    let mut brute = enemy("Brute", 1_000_000, 100);
    brute.atk = 1_000;
    brute.skills = vec![7];
    let mut mute = enemy("Mute", 1_000_000, 100);
    mute.skills = vec![999];
    let breaker = cached(serde_json::json!({
        "com2us_id": 7, "name": "Crack", "slot": 1, "passive": false, "hits": 1,
        "multiplier_formula": "1.0*{ATK}", "multiplier_formula_raw": [["ATK", "*", 1.0]],
        "upgrades": [], "id": 7, "cooltime": null, "aoe": false,
        "effects": [{"name": "Decrease DEF", "chance": 100.0, "quantity": 2.0,
            "single_target": true, "aoe": false, "self_effect": false, "all": false,
            "on_death": false, "note": ""}]
    }));
    let f = floor(vec![vec![brute, mute]]);
    let mut p = plan(vec![wave(1, false, Some(vec![turn(0, Some(1), 0)]))], 1);
    p.tank = Some(0);
    let mut tank = slow_team(1_000_000).remove(0);
    tank.name = "Tank".into();
    let run = simulate(&p, &[tank], &f, &Skills(vec![breaker]));
    let w = &run.waves[0];
    let brute_hits: Vec<u32> = w
        .turns
        .iter()
        .filter(|t| t.actor == Target::Enemy(0))
        .map(|t| t.hits[0].damage)
        .collect();
    // ATK 1 000 × 1000 / (1142 + 3,572 × DEF) × 1,028 × 1,5 : DEF 1 000, puis DEF↓ (300).
    assert_eq!(&brute_hits[..2], [327, 696]);
    let first = w
        .turns
        .iter()
        .find(|t| t.actor == Target::Enemy(0))
        .expect("turn");
    assert_eq!(first.applied[0].holder, Target::Ally(0));
    assert_eq!(first.applied[0].kind, EffectKind::DefBreak);
    let mute_turn = w
        .turns
        .iter()
        .find(|t| t.actor == Target::Enemy(1))
        .expect("turn");
    assert!(mute_turn.hits.is_empty() && mute_turn.skill.is_none());
    assert!(w.warnings.iter().any(|m| m.contains("Mute has no skill")));
}

/// Le boss de GB12 (vague 4, Ancient Giant, ATK 7 714, bonus de crit 15) : *Rockslide* (S1),
/// *Great Earthquake* (S2, cooldown 4, cible unique) et le passif *Fend Off*.
fn giant_skills() -> Skills {
    let one = |id: u32, name: &str, slot: i8, passive: bool, cd: Option<u8>, raw: &str| {
        let (formula, parsed) = match raw {
            "5.4" => ("5.4*{ATK}", serde_json::json!([["ATK", "*", 5.4]])),
            "8.1" => (
                "8.1*{ATK} + 120",
                serde_json::json!([["ATK", "*", 8.1, "+", 120]]),
            ),
            _ => ("8.0*{ATK}", serde_json::json!([["ATK", "*", 8.0]])),
        };
        cached(serde_json::json!({
            "com2us_id": id, "name": name, "slot": slot, "passive": passive, "hits": 1,
            "multiplier_formula": formula, "multiplier_formula_raw": parsed,
            "upgrades": [], "id": id, "cooltime": cd, "aoe": false, "effects": []
        }))
    };
    Skills(vec![
        one(100101, "Rockslide", 1, false, None, "5.4"),
        one(100106, "Great Earthquake", 2, false, Some(4), "8.1"),
        one(100116, "Fend Off (Passive)", 3, true, None, "8.0"),
    ])
}

#[test]
fn the_gb12_wave_4_giant_opens_with_its_s2_on_the_tank_then_s1() {
    let floor = Dungeons::bundled()
        .floor("Giant's Keep B12")
        .expect("GB12")
        .clone();
    let mut w = wave(4, false, Some(vec![turn(0, Some(1), 0)]));
    w.objective = vec![0];
    let mut p = plan(vec![w], 2);
    p.tank = Some(1);
    let run = simulate(&p, &slow_team(1_000_000), &floor, &giant_skills());
    let giant: Vec<&swrayon::combat::TurnLog> = run.waves[0]
        .turns
        .iter()
        .filter(|t| t.actor == Target::Enemy(0))
        .collect();
    // (8,1 × 7 714 + 120) × 1000 / (1142 + 3,572 × 1000) × 1,028 × (1 + (50 + 15) / 100).
    let s2: f64 = (8.1 * 7_714.0 + 120.0) * 1000.0 / (1142.0 + 3.572 * 1000.0) * 1.028 * 1.65;
    let s1: f64 = 5.4 * 7_714.0 * 1000.0 / (1142.0 + 3.572 * 1000.0) * 1.028 * 1.65;
    assert_eq!(giant[0].slot, Some(2));
    assert_eq!(giant[0].target, Some(Target::Ally(1)));
    assert_eq!(giant[0].hits.len(), 1);
    assert_eq!(giant[0].hits[0].damage, s2.floor() as u32);
    assert_eq!(giant[1].slot, Some(1));
    assert_eq!(giant[1].hits[0].damage, s1.floor() as u32);
    assert!(
        run.waves[0]
            .warnings
            .iter()
            .any(|m| m.contains("passives are not modeled"))
    );
}

/// Prilea S3 telle que le cache la donne (com2us 1613) : DEF↓ avec une note informative.
fn prilea_s3_real() -> Skill {
    cached(serde_json::json!({
        "com2us_id": 1613, "name": "Boar Hunt", "slot": 3, "passive": false, "hits": 1,
        "multiplier_formula": "7.0*{ATK}", "multiplier_formula_raw": [["ATK", "*", 7.0]],
        "upgrades": [], "id": 449, "cooltime": 4, "aoe": false,
        "effects": [
            {"name": "Decrease DEF", "chance": 100.0, "quantity": 2.0, "single_target": true,
             "aoe": false, "self_effect": false, "all": false, "on_death": false,
             "note": "Guaranteed to immune to stun"},
            {"name": "Stun", "chance": 100.0, "quantity": 0.0, "single_target": true,
             "aoe": false, "self_effect": false, "all": false, "on_death": false, "note": ""}
        ]
    }))
}

#[test]
fn an_informative_note_does_not_gate_the_effect() {
    let (floor, mut w) = gb12_wave_2();
    w.sequence = Some(vec![turn(0, Some(3), 1)]);
    let mut team = gb12_team();
    team[0].skills = vec![(skill(1, None), 1), (prilea_s3_real(), 1)];
    let run = simulate(&plan(vec![w], 3), &team, &floor, &no_skills());
    let first = &run.waves[0].turns[0];
    let def_break = ActiveEffect {
        holder: Target::Enemy(1),
        kind: EffectKind::DefBreak,
        turns: 2,
    };
    assert_eq!(first.applied, vec![def_break]);
    assert!(first.warnings.is_empty(), "{:?}", first.warnings);
}

#[test]
fn an_unknown_condition_warns_and_skips_the_effect() {
    let (floor, mut w) = gb12_wave_2();
    w.sequence = Some(vec![turn(0, Some(3), 1)]);
    let mut s3 = prilea_s3_real();
    s3.effects[0].note = Some("If the target is stunned".into());
    let mut team = gb12_team();
    team[0].skills = vec![(skill(1, None), 1), (s3, 1)];
    let run = simulate(&plan(vec![w], 3), &team, &floor, &no_skills());
    let first = &run.waves[0].turns[0];
    assert!(first.applied.is_empty());
    assert!(
        first
            .warnings
            .iter()
            .any(|w| w.contains("unknown condition"))
    );
}

#[test]
fn a_def_break_lands_after_the_whole_skill() {
    let foes = floor(vec![vec![foe("Dummy", "", 10_000_000, 1_000)]]);
    let multi = |with_break: bool| {
        let mut s = striking(1, None, 1.0, false);
        s.hits = 3;
        if with_break {
            s.effects = prilea_s3_real().effects[..1].to_vec();
        }
        s
    };
    let run = |with_break| {
        let p = plan(
            vec![wave(
                1,
                false,
                Some(vec![turn(0, Some(1), 0), turn(0, Some(1), 0)]),
            )],
            1,
        );
        let mut me = hitter("", 0.0, vec![multi(with_break)]);
        me.speed = 1_000;
        let run = simulate(&p, &[me], &foes, &no_skills());
        let turns = run.waves[0].turns.clone();
        let mine: Vec<u32> = turns
            .iter()
            .filter(|t| matches!(t.actor, Target::Ally(_)))
            .map(|t| t.hits[0].damage)
            .collect();
        (mine, turns[0].applied.len())
    };
    let (plain, none) = run(false);
    let (broken, applied) = run(true);
    assert_eq!((none, applied), (0, 1));
    // Les coups du skill qui pose DEF↓ valent ceux du même skill sans effet ; le suivant en profite.
    assert_eq!(broken[0], plain[0]);
    assert_eq!(plain[1], plain[0]);
    assert!(broken[1] > broken[0] * 2, "{broken:?}");
}

/// Un skill de dégâts dont l'unique effet est `name` avec la note `note`.
fn noted(name: &str, note: &str) -> Skill {
    let mut s = striking(1, None, 1.0, false);
    s.effects = vec![
        serde_json::from_value(serde_json::json!({
            "name": name, "chance": 100.0, "quantity": 2.0, "single_target": true,
            "aoe": false, "self_effect": false, "all": false, "on_death": false, "note": note
        }))
        .expect("effect JSON"),
    ];
    s
}

/// Le premier tour de Teshar (Vent) avec `skill` sur un ennemi d'élément `element`.
fn first_turn(skill: Skill, element: &str) -> swrayon::combat::TurnLog {
    let foes = floor(vec![vec![foe("Dummy", element, 10_000_000, 1_000)]]);
    let p = plan(vec![wave(1, false, Some(vec![turn(0, Some(1), 0)]))], 1);
    let mut me = hitter("Wind", 0.0, vec![skill]);
    me.speed = 1_000;
    simulate(&p, &[me], &foes, &no_skills()).waves[0].turns[0].clone()
}

#[test]
fn elemental_advantage_note_needs_the_advantage() {
    // Magic Arrow (6801) : DEF↓ « Elemental Advantage ».
    let with = first_turn(noted("Decrease DEF", "Elemental Advantage"), "Water");
    assert_eq!(with.applied.len(), 1);
    let neutral = first_turn(noted("Decrease DEF", "Elemental Advantage"), "Wind");
    let against = first_turn(noted("Decrease DEF", "Elemental Advantage"), "Fire");
    for t in [neutral, against] {
        assert!(t.applied.is_empty());
        assert!(t.warnings.is_empty(), "{:?}", t.warnings);
    }
}

#[test]
fn a_per_note_on_ignore_def_is_an_unknown_condition() {
    // Start of Attacking (13611).
    let t = first_turn(
        noted(
            "Ignore DEF",
            "Ignore 15% per Knowledge. All if 5 Knowledge.",
        ),
        "Water",
    );
    assert!(t.warnings.iter().any(|w| w.contains("unknown condition")));
    // Sans l'effet, la DEF compte : même dégât que sans la note ignorée.
    let plain = first_turn(striking(1, None, 1.0, false), "Water");
    assert_eq!(t.hits[0].damage, plain.hits[0].damage);
}

#[test]
fn hit_position_and_guaranteed_notes_apply() {
    // Fatal Mortar Bullet (13312) : Brand « Only first hit ».
    for note in [
        "Only first hit",
        "First hit",
        "1st hit",
        "2nd and 3rd hit",
        "First 3 hits",
        "Last hit",
        "one random per hit",
        "Guaranteed on enemy target",
        "After attacking.",
        "100% Chance if enemy has buffs",
    ] {
        let t = first_turn(noted("Brand", note), "Water");
        assert_eq!(t.applied.len(), 1, "{note}");
        assert!(t.warnings.is_empty(), "{note}");
    }
    let t = first_turn(noted("Brand", "If the target is stunned"), "Water");
    assert!(t.applied.is_empty() && t.warnings.len() == 1);
}

#[test]
fn suggest_sequence_gives_the_game_order_of_gb12_wave_2() {
    let (floor, mut w) = gb12_wave_2();
    w.sequence = None;
    w.one_shot = true;
    let mut p = plan(vec![w], 3);
    // Teon boost Teshar ; Prilea pose DEF↓ d'abord ; les autres jouent S1.
    p.priorities[0] = vec![
        Priority {
            slot: 3,
            target: None,
            condition: Some(Condition::NoDefBreak),
        },
        Priority {
            slot: 1,
            target: None,
            condition: None,
        },
    ];
    p.priorities[2] = vec![
        Priority {
            slot: 2,
            target: Some(PriorityTarget::Ally(1)),
            condition: None,
        },
        Priority {
            slot: 1,
            target: None,
            condition: None,
        },
    ];
    let planned = suggest_sequence(&p, &gb12_team(), &floor, &no_skills(), 2);
    let actors: Vec<usize> = planned.iter().map(|t| t.actor).collect();
    // Prilea, Teshar, Teon, puis Teshar grâce au boost de Teon.
    assert_eq!(&actors[..4], [0, 1, 2, 1]);
    assert!(planned.iter().all(|t| t.slot.is_none()));
    assert_eq!(planned[0].target, Target::Enemy(1));
    // La cible de la priorité de Teon l'emporte.
    assert_eq!(planned[2].target, Target::Ally(1));
    assert_eq!(planned[3].target, Target::Enemy(1));
    // Vague en trop : rien.
    assert!(suggest_sequence(&p, &gb12_team(), &floor, &no_skills(), 9).is_empty());
}

#[test]
fn suggest_sequence_stops_after_twelve_allied_turns() {
    let floor = floor(vec![vec![enemy("Wall", 1_000_000_000, 1)]]);
    let mut team = vec![fighter("A", 0, 100)];
    team[0].skills = vec![(skill(1, None), 1)];
    let w = wave(1, false, None);
    let planned = suggest_sequence(&plan(vec![w], 1), &team, &floor, &no_skills(), 1);
    assert_eq!(planned.len(), 12);
}

#[test]
fn suggest_sequence_survives_an_enemy_playing_first_in_a_one_shot_wave() {
    // Le boss plus rapide joue avant tout le monde : la vague ne passera pas en un tour, mais la
    // suggestion donne quand même l'ordre des alliés jusqu'au tour ennemi suivant.
    let floor = floor(vec![vec![enemy("Boss", 1_000_000_000, 200)]]);
    let mut team = vec![fighter("A", 0, 100)];
    team[0].skills = vec![(skill(1, None), 1)];
    let w = wave(1, true, None);
    let planned = suggest_sequence(&plan(vec![w], 1), &team, &floor, &no_skills(), 1);
    assert!(!planned.is_empty());
}

/// Le coup d'un skill à un coup (`striking(.., 3.0, ..)`, CR 100 contre le même élément) avec le
/// CD `cd` (en %), à la main : 3 × ATK 2 000 × (1 + 0,2 + CD) × 1000 / (1142 + 3,572 × DEF) ×
/// ALLY_VARIANCE.
fn crit_by_hand(cd: f64, def: f64) -> u32 {
    (3.0 * 2_000.0 * (1.2 + cd / 100.0) * 1000.0 / (1142.0 + 3.572 * def) * ALLY_VARIANCE).floor()
        as u32
}

fn geared(mods: DmgMods, relic: RelicBonus, skills: Vec<Skill>) -> Fighter {
    Fighter {
        gear: FighterGear { mods, relic },
        ..hitter("Wind", 100.0, skills)
    }
}

fn first_hit(allies: &[Fighter], hp: u32, def: u32, slot: u8) -> swrayon::combat::HitLog {
    let floor = floor(vec![vec![foe("Golem", "Wind", hp, def)]]);
    let w = wave(1, false, Some(vec![turn(0, Some(slot), 0)]));
    let run = simulate(&plan(vec![w], 1), allies, &floor, &no_skills());
    run.waves[0].turns[0].hits[0].clone()
}

#[test]
fn a_target_dies_on_the_second_hit_of_a_three_hit_skill() {
    let mut s = striking(1, None, 3.0, false);
    s.hits = 3;
    let one = by_hand(100.0).floor() as u32;
    // Le 1er coup laisse la cible en vie, le 2e la tue : le 3e est perdu.
    let hp = one + one / 2;
    let hit = first_hit(&[hitter("Wind", 15.0, vec![s])], hp, 100, 1);
    assert_eq!(hit.hits, vec![one, one]);
    assert_eq!(hit.damage, 2 * one);
    assert_eq!(hit.hp_left, 0);
}

#[test]
fn a_three_hit_skill_on_a_survivor_lands_every_hit() {
    let mut s = striking(1, None, 3.0, false);
    s.hits = 3;
    let one = by_hand(100.0).floor() as u32;
    let hit = first_hit(&[hitter("Wind", 15.0, vec![s])], 1_000_000, 100, 1);
    assert_eq!(hit.hits, vec![one; 3]);
    assert_eq!(hit.hp_left, 1_000_000 - 3 * one);
}

#[test]
fn single_target_crit_dmg_is_ignored_on_an_aoe_skill() {
    let mods = DmgMods {
        single_cd: 100.0,
        ..DmgMods::default()
    };
    let single = geared(
        mods,
        RelicBonus::default(),
        vec![striking(1, None, 3.0, false)],
    );
    let aoe = geared(
        mods,
        RelicBonus::default(),
        vec![striking(1, None, 3.0, true)],
    );
    let big = 1_000_000;
    assert_eq!(
        first_hit(&[single], big, 100, 1).damage,
        crit_by_hand(180.0, 100.0)
    );
    assert_eq!(
        first_hit(&[aoe], big, 100, 1).damage,
        crit_by_hand(80.0, 100.0)
    );
}

#[test]
fn slot_first_hit_and_hp_crit_dmg_apply_per_hit() {
    let mods = DmgMods {
        skill_cd: [0.0, 10.0, 0.0, 0.0],
        first_hit_cd: 20.0,
        high_hp_cd: 40.0,
        low_hp_cd: 100.0,
        ..DmgMods::default()
    };
    let mut s = striking(2, None, 3.0, true);
    s.hits = 2;
    let f = geared(mods, RelicBonus::default(), vec![s]);
    let hp = 1_000_000;
    let hit = first_hit(&[f], hp, 100, 2);
    // Coup 1 : CD 80 + 10 (S2) + 20 (1er coup) + 40 × 100 % + 100 × 0 % = 150, cible à PV pleins.
    let first = crit_by_hand(150.0, 100.0);
    assert_eq!(hit.hits[0], first);
    // Coup 2 : PV à (hp - first) / hp ; plus de 411.
    let rate = f64::from(hp - first) / f64::from(hp);
    let cd = 80.0 + 10.0 + 40.0 * rate + 100.0 * (1.0 - rate);
    assert_eq!(hit.hits[1], crit_by_hand(cd, 100.0));
}

#[test]
fn element_dmg_conquest_and_additional_damage_count() {
    let wind = 3; // Vent, id de l'export
    assert_eq!(element_name(wind), "Wind");
    let mut mods = DmgMods {
        additional: [0.0, 1.0, 0.0, 0.0],
        ..DmgMods::default()
    };
    mods.element_dmg[usize::from(wind - 1)] = 10.0;
    let relic = RelicBonus {
        dmg_pct: 5.0,
        ..RelicBonus::default()
    };
    let f = geared(mods, relic, vec![striking(1, None, 3.0, false)]);
    let hit = first_hit(&[f], 1_000_000, 100, 1);
    // (3 × 2 000 × 2,0 × 1,15 × défense × variance (ALLY_VARIANCE)) + 1 % de l'ATK par coup.
    let def = 1000.0 / (1142.0 + 3.572 * 100.0);
    let expected: f64 = 3.0 * 2_000.0 * 2.0 * 1.15 * def * ALLY_VARIANCE + 20.0;
    assert_eq!(hit.damage, expected.floor() as u32);
}

/// Un skill à `ATK × (2 − PV % du lanceur)`.
fn bloodthirst() -> Skill {
    let mut s = skill(1, None);
    s.multiplier_formula_raw = serde_json::from_str(
        r#"[["ATK", "*", 1.0], ["*"], ["ATTACK_CUR_HP_RATE", "*", -1.0, "+", 2.0]]"#,
    )
    .expect("formula");
    s
}

#[test]
fn the_hp_selector_changes_an_attack_cur_hp_rate_formula() {
    let floor = floor(vec![vec![foe("Golem", "Wind", 1_000_000, 100)]]);
    let play = |hp: Option<HpState>, low_hp: f64| {
        let mut ally = hitter("Wind", 15.0, vec![bloodthirst()]);
        ally.hp = 5_000;
        let mut t = turn(0, Some(1), 0);
        t.hp = hp;
        let mut p = plan(vec![wave(1, false, Some(vec![t]))], 1);
        p.low_hp = low_hp;
        let run = simulate(&p, &[ally], &floor, &no_skills());
        // Les PV simulés du lanceur ne bougent pas.
        assert_eq!(run.waves[0].turns[0].allies_hp, vec![5_000]);
        run.waves[0].turns[0].hits[0].damage
    };
    let by = |rate: f64| {
        (2_000.0 * (2.0 - rate) * 1000.0 / (1142.0 + 3.572 * 100.0) * ALLY_VARIANCE).floor() as u32
    };
    assert_eq!(play(None, 30.0), by(0.5));
    assert_eq!(play(Some(HpState::Full), 30.0), by(1.0));
    assert_eq!(play(Some(HpState::Low), 30.0), by(0.3));
    assert_eq!(play(Some(HpState::Low), 10.0), by(0.1));
}

#[test]
fn the_atk_buff_effect_scales_the_atk_up_value() {
    let mods = DmgMods {
        atk_buff: 11.0,
        ..DmgMods::default()
    };
    // 50 % × 1,11 = 55,5, compté 55 %.
    assert_eq!(mods.atk_buff_value(0.5), 0.55);
    assert_eq!(DmgMods::default().atk_buff_value(0.5), 0.5);
}

#[test]
fn enemy_hits_are_cut_by_received_effects_and_resolute() {
    let (floor, w) = boss_wave();
    let kuhn_element = floor.waves[1][1].element.clone();
    let run = |gear: FighterGear| {
        let mut team = slow_team(1_000_000);
        team[1].gear = gear;
        let mut p = plan(vec![w.clone()], 2);
        p.tank = Some(1);
        let run = simulate(&p, &team, &floor, &kuhn_skills());
        kuhn_turns(&run.waves[0])[0].hits[1].damage
    };
    assert_eq!(run(FighterGear::default()), 8_377);
    // 214 : le CD de Kuhn passe de 50 à 30.
    let cd = DmgMods {
        cd_received: 20.0,
        ..DmgMods::default()
    };
    let base = (1.8 * 9_394.0 + 2.5 * 2_549.0) * 1000.0 / (1142.0 + 3.572 * 1000.0) * 1.028;
    let by =
        |cd: f64, reduction: f64| (base * (1.0 + cd + 0.15) * (1.0 - reduction)).floor() as u32;
    assert_eq!(by(0.5, 0.0), 8_377);
    assert_eq!(
        run(FighterGear {
            mods: cd,
            ..Default::default()
        }),
        by(0.3, 0.0)
    );
    // 305–309 (l'élément de Kuhn) et Resolute s'additionnent : 10 % + 5 %.
    let mut element = DmgMods::default();
    let id = (1..=5u8)
        .find(|&e| element_name(e) == kuhn_element)
        .expect("element");
    element.element_received[usize::from(id - 1)] = 10.0;
    let relic = RelicBonus {
        reduction: 5.0,
        ..RelicBonus::default()
    };
    let gear = FighterGear {
        mods: element,
        relic,
    };
    assert_eq!(run(gear), by(0.5, 0.15));
    // Un autre élément ne compte pas.
    let other = DmgMods {
        element_received: std::array::from_fn(
            |i| if i == usize::from(id - 1) { 0.0 } else { 50.0 },
        ),
        ..DmgMods::default()
    };
    assert_eq!(
        run(FighterGear {
            mods: other,
            ..Default::default()
        }),
        8_377
    );
}

#[test]
fn slot_and_first_hit_crit_dmg_apply_to_a_damaging_passive() {
    let mods = DmgMods {
        skill_cd: [0.0, 0.0, 50.0, 0.0],
        first_hit_cd: 20.0,
        ..DmgMods::default()
    };
    let f = geared(
        mods,
        RelicBonus::default(),
        vec![striking(1, None, 3.0, false), tempest()],
    );
    let floor = floor(vec![vec![foe("Golem", "Wind", 10_000_000, 100)]]);
    let w = wave(1, false, Some(vec![turn(0, Some(1), 0)]));
    let run = simulate(&plan(vec![w], 1), &[f], &floor, &no_skills());
    let passive = run.waves[0].turns[0].passive.as_ref().expect("passive");
    // 3,7 × ATK 2 000 × (1 + 0,3 de montées + CD 80 + 50 (S3) + 20 (1er coup)).
    let expected: f64 =
        3.7 * 2_000.0 * (1.3 + 1.5) * 1000.0 / (1142.0 + 3.572 * 100.0) * ALLY_VARIANCE;
    assert_eq!(passive.hits[0].damage, expected.floor() as u32);
}

/// Un tour ` no_kill` qui tue sa cible fait échouer la vague ; sans le suffixe, elle est nettoyée.
#[test]
fn a_no_kill_turn_that_kills_fails_the_wave() {
    let allies = vec![hitter("Fire", 15.0, vec![striking(1, None, 3.0, false)])];
    let floor = floor(vec![vec![foe("Golem", "Wind", 1_000, 0)]]);
    let mut t = turn(0, Some(1), 0);
    t.no_kill = true;
    let run = simulate(
        &plan(vec![wave(1, true, Some(vec![t]))], 1),
        &allies,
        &floor,
        &no_skills(),
    );
    let failure = run.failure().cloned();
    assert_eq!(
        failure,
        Some(Failure::Overkill {
            actor: "Teshar".into(),
            target: "Golem".into()
        })
    );
    assert_eq!(
        failure.unwrap().to_string(),
        "Teshar killed Golem too early"
    );
    let t = turn(0, Some(1), 0);
    let run = simulate(
        &plan(vec![wave(1, true, Some(vec![t]))], 1),
        &allies,
        &floor,
        &no_skills(),
    );
    assert_eq!(run.waves[0].status, WaveStatus::Cleared);
}

/// Prilea (forte) puis Teshar (S1 + Tempest) sur le Golem. Dans la borne, Prilea tue le Golem :
/// le S1 de Teshar ne touche rien et Tempest ne part pas, ce qu'un vrai Prilea plus faible
/// n'aurait pas fait. La borne ne dit rien. Avec ` no_kill` sur le tour de Prilea, le Golem
/// garde 1 PV, Teshar le tue et Tempest frappe le Crystal : la borne vaut. En vrai, Prilea tue
/// le Golem malgré ` no_kill` : la vague échoue.
#[test]
fn the_bound_needs_living_targets_and_caps_no_kill_turns() {
    let mut tempest = striking(3, Some(3), 3.7, true);
    tempest.name = "Tempest (Passive)".into();
    tempest.passive = true;
    let prilea = Fighter {
        name: "Prilea".into(),
        ..hitter("Fire", 15.0, vec![striking(1, None, 10.0, false)])
    };
    let teshar = Fighter {
        position: 1,
        ..hitter("Fire", 15.0, vec![striking(1, None, 1.0, false), tempest])
    };
    let allies = vec![prilea, teshar];
    let floor = floor(vec![vec![
        foe("Golem", "Wind", 10_000, 0),
        foe("Crystal", "Wind", 100_000, 0),
    ]]);
    let sequence = |no_kill: bool| {
        let mut first = turn(0, Some(1), 0);
        first.no_kill = no_kill;
        let p = plan(
            vec![wave(1, true, Some(vec![first, turn(1, Some(1), 0)]))],
            2,
        );
        CombatPlan {
            waves: vec![WavePlan {
                objective: vec![0, 1],
                ..p.waves[0].clone()
            }],
            ..p
        }
    };
    assert_eq!(
        simulate_bound(&sequence(false), &allies, &floor, &no_skills()),
        None
    );

    let run = simulate_bound(&sequence(true), &allies, &floor, &no_skills()).unwrap();
    let turns = &run.waves[0].turns;
    assert_eq!(turns[0].hits[0].hp_left, 1);
    assert_eq!(turns[1].hits[0].hp_left, 0);
    let passive = turns[1].passive.as_ref().expect("Tempest fires");
    assert!(passive.hits.iter().any(|h| h.target_name == "Crystal"));
    assert!(matches!(run.failure(), Some(Failure::Missing { .. })));

    let real = simulate(&sequence(true), &allies, &floor, &no_skills());
    assert!(matches!(real.failure(), Some(Failure::Overkill { .. })));
}

/// Borne : Prilea tue le Golem, puis sa liste de priorités lit `if def_break` sur le Golem mort.
/// En vrai, vivant, il aurait pu porter DEF↓ et faire choisir un autre skill : la borne ne dit
/// rien. Sans condition, elle vaut.
#[test]
fn the_bound_ignores_conditions_read_on_dead_enemies() {
    let prilea = Fighter {
        name: "Prilea".into(),
        ..hitter(
            "Fire",
            15.0,
            vec![
                striking(1, None, 10.0, false),
                striking(2, None, 1.0, true),
                striking(3, None, 1.0, true),
            ],
        )
    };
    let allies = vec![prilea];
    let floor = floor(vec![vec![
        foe("Golem", "Wind", 1_000, 0),
        foe("Crystal", "Wind", 1_000_000, 0),
    ]]);
    let entry = |slot: u8, condition: Option<Condition>| Priority {
        slot,
        target: None,
        condition,
    };
    let bound = |list: Vec<Priority>| {
        let p = plan(
            vec![wave(
                1,
                true,
                Some(vec![turn(0, Some(1), 0), turn(0, None, 0)]),
            )],
            1,
        );
        let p = CombatPlan {
            priorities: vec![list],
            waves: vec![WavePlan {
                objective: vec![0, 1],
                ..p.waves[0].clone()
            }],
            ..p
        };
        simulate_bound(&p, &allies, &floor, &no_skills())
    };
    let conditional = vec![entry(2, Some(Condition::DefBreak)), entry(3, None)];
    assert_eq!(bound(conditional), None);
    assert!(bound(vec![entry(3, None)]).is_some());
}

#[test]
fn allied_skill_below_max_plays_with_the_max_level_cooldown() {
    let mut teshar = fighter("Teshar", 0, 100);
    // S2 : cooltime 4, 3 au niveau max (2) ; l'export le donne au niveau 1.
    teshar.skills[1].0.cooltime = Some(4);
    teshar.skills[1].0.upgrades = vec![swrayon::skills::Upgrade {
        effect: "Cooltime Turn -1".into(),
        amount: 1.0,
    }];
    assert_eq!(teshar.skills_not_max(), vec![(2, 1, 2)]);
    let floor = floor(vec![vec![enemy("A", 10, 1)]]);
    // Au niveau 1 le cooldown vaudrait 4 : S2 ne reviendrait qu'au tour 5.
    let seq = vec![
        turn(0, Some(2), 0),
        turn(0, Some(1), 0),
        turn(0, Some(1), 0),
        turn(0, Some(2), 0),
    ];
    let plan = plan(vec![wave(1, false, Some(seq))], 1);
    let allies = [teshar];
    let run = simulate(&plan, &allies, &floor, &no_skills());
    assert!(!matches!(run.failure(), Some(Failure::OnCooldown { .. })));
    assert_eq!(run.waves[0].turns.len(), 4);
    let text = swrayon::combat::render(&run, &allies, &floor);
    assert!(
        text.contains("Alert: Teshar S2 is level 1/2 in the export: simulated at max"),
        "{text}"
    );
}

/// Shaina S3 *Precision* (passif, com2us 12612) : DEF↓ 1 tour à chaque attaque, sur la cible
/// d'un skill mono-cible et sur tous les ennemis d'un AoE. Sans le passif, rien.
#[test]
fn shaina_breaks_def_with_every_attack() {
    let precision = cached(serde_json::json!({
        "com2us_id": 12612, "name": "Precision (Passive)", "slot": 3, "passive": true,
        "hits": 0, "multiplier_formula": "", "multiplier_formula_raw": [],
        "upgrades": [], "id": 1954, "cooltime": null, "aoe": false, "effects": []
    }));
    let shaina = |passive: bool| {
        let mut skills = vec![
            striking(1, None, 1.0, false),
            striking(2, Some(4), 1.0, true),
        ];
        if passive {
            skills.push(precision.clone());
        }
        hitter("Fire", 15.0, skills)
    };
    let floor = floor(vec![vec![
        foe("Crystal", "Light", 1_000_000, 1_000),
        foe("Crystal", "Light", 1_000_000, 1_000),
        foe("Crystal", "Light", 1_000_000, 1_000),
    ]]);
    let w = wave(
        1,
        false,
        Some(vec![turn(0, Some(1), 1), turn(0, Some(2), 0)]),
    );
    let run = |passive: bool| {
        let run = simulate(
            &plan(vec![w.clone()], 1),
            &[shaina(passive)],
            &floor,
            &no_skills(),
        );
        let mine: Vec<Vec<ActiveEffect>> = run.waves[0]
            .turns
            .iter()
            .filter(|t| matches!(t.actor, Target::Ally(_)))
            .map(|t| t.applied.clone())
            .collect();
        mine
    };
    let broken = |i: usize| ActiveEffect {
        holder: Target::Enemy(i),
        kind: EffectKind::DefBreak,
        turns: 1,
    };
    let with = run(true);
    assert_eq!(with[0], vec![broken(1)]);
    assert_eq!(with[1], vec![broken(0), broken(1), broken(2)]);
    assert!(run(false).iter().all(Vec::is_empty));
}

// --- Attaques groupées ---------------------------------------------------------------------

/// Un effet `name` de quantité `q` et de note `note`.
fn effect_q(name: &str, q: f64, note: &str) -> swrayon::skills::SkillEffect {
    serde_json::from_value(
        serde_json::json!({"name": name, "chance": 100.0, "quantity": q,
        "single_target": true, "aoe": false, "self_effect": true, "all": false,
        "on_death": false, "note": note}),
    )
    .unwrap()
}

/// Un skill de dégâts `mult` × ATK avec ces effets.
fn coop_skill(slot: i8, mult: f64, effects: Vec<swrayon::skills::SkillEffect>) -> Skill {
    let mut s = striking(slot, if slot == 1 { None } else { Some(3) }, mult, false);
    s.com2us_id = 50_000 + slot as u32;
    s.effects = effects;
    s
}

/// Un membre de l'équipe à `master_id` (famille = master_id / 100), CR 100.
fn member(name: &str, position: usize, master_id: u32, skills: Vec<Skill>) -> Fighter {
    Fighter {
        name: name.into(),
        position,
        master_id,
        speed: 300 - position as u32 * 10,
        ..hitter("Water", 100.0, skills)
    }
}

/// Sabrina S3 *Female Warrior*, passif (com2us 12711).
fn female_warrior() -> Skill {
    let mut s = skill(3, None);
    s.com2us_id = 12711;
    s.name = "Female Warrior (Passive)".into();
    s.passive = true;
    s
}

/// Talia, Shaina (Chakram Dancers), Sabrina (Boomerang Warrior, avec ou sans son passif),
/// Icaru (Team Up, jusqu'à 3 alliés) et Julie.
fn twins(sabrina_passive: bool) -> Vec<Fighter> {
    let with_boomerang = || effect_q("Ally Attack", 1.0, "1 Boomerang Warrior only");
    let talia_s3 = coop_skill(
        3,
        3.8,
        vec![
            effect_q("Ally Attack", 1.0, "1 Boomerang Warrior"),
            effect_q("Increase Damage", 50.0, "To the enemy with half or less HP"),
            effect_q("Increase Damage", 50.0, "Ally Attacker Application"),
        ],
    );
    let mut sabrina = vec![coop_skill(
        1,
        3.4,
        vec![effect_q("Ally Attack", 1.0, "1 Chakram Dancer only")],
    )];
    if sabrina_passive {
        sabrina.push(female_warrior());
    }
    vec![
        member(
            "Talia",
            0,
            21911,
            vec![coop_skill(1, 2.0, vec![with_boomerang()]), talia_s3],
        ),
        member(
            "Shaina",
            1,
            21912,
            vec![coop_skill(1, 2.0, vec![with_boomerang()])],
        ),
        member("Sabrina", 2, 22011, sabrina),
        member(
            "Icaru",
            3,
            11031,
            vec![
                coop_skill(1, 4.5, vec![]),
                coop_skill(
                    2,
                    4.5,
                    vec![effect_q("Ally Attack", 3.0, "Up to 3 based on defense")],
                ),
            ],
        ),
        member("Julie", 4, 13911, vec![coop_skill(1, 1.9, vec![])]),
    ]
}

/// Un tour de `actor` au slot `slot` sur l'ennemi 0, avec `with`.
fn coop_turn(actor: usize, slot: u8, with: Option<Vec<usize>>) -> PlannedTurn {
    PlannedTurn {
        with,
        ..turn(actor, Some(slot), 0)
    }
}

/// Le premier tour de `sequence` (son lanceur joue d'abord), ou l'échec de la vague. Deux
/// ennemis de `hp` PV.
fn play_coop(
    team: &[Fighter],
    sequence: Vec<PlannedTurn>,
    hp: u32,
) -> Result<swrayon::combat::TurnLog, Failure> {
    let mut team = team.to_vec();
    team[sequence[0].actor].speed = 1_000;
    let floor = floor(vec![vec![
        foe("Crystal", "Light", hp, 1_000),
        foe("Crystal", "Light", hp, 1_000),
    ]]);
    let p = plan(vec![wave(1, false, Some(sequence))], team.len());
    let run = simulate(&p, &team, &floor, &no_skills());
    if let Some(f) = run.failure()
        && !matches!(f, Failure::Missing { .. })
    {
        return Err(f.clone());
    }
    Ok(run.waves[0]
        .turns
        .iter()
        .find(|t| matches!(t.actor, Target::Ally(_)))
        .cloned()
        .expect("an allied turn"))
}

const BIG: u32 = 10_000_000;
const TALIA: usize = 0;
const SHAINA: usize = 1;
const SABRINA: usize = 2;
const ICARU: usize = 3;
const JULIE: usize = 4;

/// Sans `with`, le premier allié possible : Sabrina pour un Chakram Dancer, Talia (avant
/// Shaina) pour Sabrina ; il joue son S1 sur la cible. Julie n'a pas d'attaque groupée.
#[test]
fn the_first_possible_ally_attacks_together_by_default() {
    let team = twins(false);
    let t = play_coop(&team, vec![coop_turn(SHAINA, 1, None)], BIG).unwrap();
    assert_eq!(t.together.len(), 1);
    assert_eq!(t.together[0].ally_name, "Sabrina");
    assert_eq!(t.together[0].hits[0].target, Target::Enemy(0));
    assert!(t.together[0].hits[0].damage > 0);

    let t = play_coop(&team, vec![coop_turn(SABRINA, 1, None)], BIG).unwrap();
    assert_eq!(t.together.len(), 1);
    assert_eq!(t.together[0].ally_name, "Talia");

    let t = play_coop(&team, vec![coop_turn(JULIE, 1, None)], BIG).unwrap();
    assert!(t.together.is_empty());
}

/// ` with` choisit l'allié (Shaina plutôt que Talia), et refuse un allié hors de la famille ou
/// en trop ; le Team Up d'Icaru en accepte jusqu'à 3, de n'importe quelle famille.
#[test]
fn with_picks_the_allies_and_checks_them() {
    let team = twins(false);
    let t = play_coop(&team, vec![coop_turn(SABRINA, 1, Some(vec![SHAINA]))], BIG).unwrap();
    assert_eq!(t.together[0].ally_name, "Shaina");
    for with in [vec![JULIE], vec![TALIA, SHAINA]] {
        let failed = play_coop(&team, vec![coop_turn(SABRINA, 1, Some(with.clone()))], BIG);
        assert!(
            matches!(failed, Err(Failure::Invalid(_))),
            "{with:?}: {failed:?}"
        );
    }

    let three = Some(vec![JULIE, SHAINA, SABRINA]);
    let t = play_coop(&team, vec![coop_turn(ICARU, 2, three)], BIG).unwrap();
    let names: Vec<&str> = t.together.iter().map(|c| c.ally_name.as_str()).collect();
    assert_eq!(names, ["Julie", "Shaina", "Sabrina"]);
    let four = Some(vec![JULIE, SHAINA, SABRINA, TALIA]);
    let failed = play_coop(&team, vec![coop_turn(ICARU, 2, four)], BIG);
    assert!(matches!(failed, Err(Failure::Invalid(_))));
    // Sans with : un seul allié, le premier.
    let t = play_coop(&team, vec![coop_turn(ICARU, 2, None)], BIG).unwrap();
    assert_eq!(t.together.len(), 1);
    assert_eq!(t.together[0].ally_name, "Talia");
}

fn ratio(a: u32, b: u32) -> f64 {
    f64::from(a) / f64::from(b)
}

/// Talia S3 : +50 % pour l'allié qui attaque avec elle, et +50 % sur ses coups contre une cible
/// à 50 % de PV ou moins (PV lus avant chaque coup).
#[test]
fn talia_s3_boosts_her_partner_and_hits_harder_at_low_hp() {
    let mut team = twins(false);
    team[TALIA].skills[1].0.hits = 2;
    let s1 = play_coop(&team, vec![coop_turn(TALIA, 1, None)], BIG).unwrap();
    let s3 = play_coop(&team, vec![coop_turn(TALIA, 3, None)], BIG).unwrap();
    assert_eq!(s3.together[0].ally_name, "Sabrina");
    let partner = ratio(s3.together[0].hits[0].damage, s1.together[0].hits[0].damage);
    assert!((partner - 1.5).abs() < 1e-3, "partner ×{partner}");

    // Cible pleine : deux coups égaux. Cible à 2d − 1 PV : le 2e coup part sous 50 %.
    let per_hit = &s3.hits[0].hits;
    assert_eq!(per_hit[0], per_hit[1]);
    let d = per_hit[0];
    let low = play_coop(&team, vec![coop_turn(TALIA, 3, None)], 2 * d - 1).unwrap();
    let second = ratio(low.hits[0].hits[1], d);
    assert!((second - 1.5).abs() < 1e-3, "second hit ×{second}");
}

/// *Female Warrior* : avec Sabrina dans l'équipe, Sabrina et les Chakram Dancers font +20 % sur
/// un ennemi sans effet bénéfique ; Julie (autre famille) rien.
#[test]
fn sabrina_passive_adds_20_percent_to_her_and_the_chakram_dancers() {
    let plain = twins(false);
    let warrior = twins(true);
    for (actor, expected) in [(SHAINA, 1.2), (JULIE, 1.0)] {
        let a = play_coop(&plain, vec![coop_turn(actor, 1, None)], BIG).unwrap();
        let b = play_coop(&warrior, vec![coop_turn(actor, 1, None)], BIG).unwrap();
        let r = ratio(b.hits[0].damage, a.hits[0].damage);
        assert!((r - expected).abs() < 1e-3, "actor {actor}: ×{r}");
    }
    // Sabrina, qui attaque avec Shaina, en profite aussi.
    let a = play_coop(&plain, vec![coop_turn(SHAINA, 1, None)], BIG).unwrap();
    let b = play_coop(&warrior, vec![coop_turn(SHAINA, 1, None)], BIG).unwrap();
    let r = ratio(b.together[0].hits[0].damage, a.together[0].hits[0].damage);
    assert!((r - 1.2).abs() < 1e-3, "Sabrina ×{r}");
}

/// Shaina qui attaque avec Sabrina pose son DEF↓ (passif) : ses passifs jouent aussi en
/// attaque groupée.
#[test]
fn a_partner_plays_its_passives() {
    let mut team = twins(false);
    let precision = cached(serde_json::json!({
        "com2us_id": 12612, "name": "Precision (Passive)", "slot": 3, "passive": true,
        "hits": 0, "multiplier_formula": "", "multiplier_formula_raw": [],
        "upgrades": [], "id": 1954, "cooltime": null, "aoe": false, "effects": []
    }));
    team[SHAINA].skills.push((precision, 1));
    let t = play_coop(&team, vec![coop_turn(SABRINA, 1, Some(vec![SHAINA]))], BIG).unwrap();
    assert!(
        t.applied
            .iter()
            .any(|e| e.kind == EffectKind::DefBreak && e.holder == Target::Enemy(0)),
        "{:?}",
        t.applied
    );
}

#[test]
fn the_editor_offers_the_partners_the_engine_accepts() {
    let team = twins(false);
    let families: Vec<u32> = team.iter().map(|f| f.master_id / 100).collect();
    let partners = |actor: usize, slot: usize| {
        swrayon::combat::partners(&team[actor].skills[slot].0, actor, &families)
    };
    // Sabrina S1 : un Chakram Dancer ; Icaru S2 : jusqu'à 3 alliés, n'importe lesquels.
    assert_eq!(partners(SABRINA, 0), Some((vec![TALIA, SHAINA], 1)));
    assert_eq!(
        partners(ICARU, 1),
        Some((vec![TALIA, SHAINA, SABRINA, JULIE], 3))
    );
    // Talia S3 : la seule Boomerang Warrior ; un skill sans attaque groupée : rien.
    assert_eq!(partners(TALIA, 1), Some((vec![SABRINA], 1)));
    assert_eq!(partners(ICARU, 0), None);
}
