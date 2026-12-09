use swrayon::combat::{
    CombatPlan, Condition, Failure, Fighter, PlannedTurn, Priority, PriorityTarget, Target,
    WavePlan, WaveStatus, simulate,
};
use swrayon::config::Team;
use swrayon::dungeons::{Enemy, Floor};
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
