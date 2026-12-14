use swrayon::assign;
use swrayon::config::{Boost, Team};
use swrayon::export::{Effect, Monster, Rune, Stat};
use swrayon::turns::{self, TurnOrder};

/// Vitesse de combat avec le bonus du compte de 15 % : base, plus `runes` de SPD sur une rune.
fn speed(base: f64, runes: f64) -> u32 {
    let m = Monster {
        unit_id: 1,
        master_id: 1,
        level: 40,
        stars: 6,
        element: 1,
        base: [10000.0, 800.0, 500.0, base, 15.0, 50.0, 15.0, 0.0],
        skills: Vec::new(),
    };
    let rune = Rune {
        id: 1,
        slot: 2,
        set_id: 15,
        stars: 6,
        upgrade: 15,
        main: Effect {
            stat: Stat::Spd,
            value: runes,
        },
        innate: None,
        subs: vec![],
        owner: None,
        ancient: false,
        locked: false,
        rarity: 5,
    };
    let c = swrayon::search::BuildCriteria {
        spd_bonus_pct: 15.0,
        ..Default::default()
    };
    assign::combat_speed(&m, &[&rune], &c) as u32
}

/// Valeurs par défaut de GAC : Prilea, Teshar, Konamiya, Luna, Homunculus (unit_id 1 à 5).
fn gac_speeds() -> Vec<(String, u32)> {
    [
        ("Prilea", 105.0, 84.0),
        ("Teshar", 114.0, 47.0),
        ("Konamiya", 91.0, 66.0),
        ("Luna", 103.0, 51.0),
        ("Homunculus", 101.0, 0.0),
    ]
    .into_iter()
    .map(|(n, b, r)| (n.to_string(), speed(b, r)))
    .collect()
}

fn gac_team(enemies: Vec<u32>) -> Team {
    Team {
        name: "giants".into(),
        members: vec![1, 2, 3, 4, 5],
        preset: true,
        opens: 0,
        enemies,
        boosts: vec![
            Boost {
                booster: 3,
                target: Some(2),
            },
            Boost {
                booster: 4,
                target: Some(4),
            },
        ],
    }
}

fn names(order: &TurnOrder) -> Vec<&str> {
    order.turns.iter().map(|(_, n)| n.as_str()).collect()
}

#[test]
fn combat_speed_is_ceiled_with_account_bonus() {
    // 105 × 1,15 + 84 = 204,75 ; 101 × 1,15 = 116,15.
    let speeds: Vec<u32> = gac_speeds().iter().map(|s| s.1).collect();
    assert_eq!(speeds, [205, 179, 171, 170, 117]);
}

#[test]
fn reproduces_gac_turn_order_and_finds_the_cut() {
    let order = turns::simulate(&gac_team(vec![169, 90]), &gac_speeds());
    // L'ordre attendu de GAC, puis le Golem (169) passe avant Homunculus.
    assert_eq!(
        names(&order)[..5],
        ["Prilea", "Teshar", "Konamiya", "Teshar", "Luna"]
    );
    assert_eq!(
        order.turns,
        [
            (7, "Prilea"),
            (8, "Teshar"),
            (9, "Konamiya"),
            (10, "Teshar"),
            (11, "Luna"),
            (12, "Enemy 1 (169)"),
            (13, "Luna"),
            (14, "Homunculus"),
        ]
        .map(|(t, n)| (t, n.to_string()))
    );
    assert_eq!(
        order.cut.as_deref(),
        Some("tick 12: Enemy 1 (169) plays before Homunculus")
    );
}

#[test]
fn slow_enemy_does_not_cut() {
    let order = turns::simulate(&gac_team(vec![90]), &gac_speeds());
    assert_eq!(order.cut, None);
    assert_eq!(names(&order).last(), Some(&"Homunculus"));
    assert!(!names(&order).contains(&"Enemy 1 (90)"));
}

#[test]
fn ties_go_to_allies_then_position() {
    let team = Team {
        name: "e".into(),
        members: vec![1, 2],
        preset: true,
        opens: 0,
        enemies: vec![100],
        boosts: vec![],
    };
    let speeds = [("A".to_string(), 100), ("B".to_string(), 100)];
    let order = turns::simulate(&team, &speeds);
    // Tick 15 : trois barres à 105, A (à gauche) joue ; tick 16 : B et l'ennemi à 112, B joue.
    assert_eq!(order.turns, [(15, "A".to_string()), (16, "B".to_string())]);
    assert_eq!(order.cut, None);
}

/// Égalité exacte entre vitesses différentes : au tick 24, l'allié (61 × 7 × 24) et l'ennemi,
/// qui a joué au tick 12 (122 × 7 × 12), sont tous deux à 102,48 %. En flottants, l'ennemi
/// passerait d'un ulp devant.
#[test]
fn exact_tie_between_different_speeds_goes_to_the_ally() {
    let team = Team {
        name: "e".into(),
        members: vec![1],
        preset: true,
        opens: 0,
        enemies: vec![122],
        boosts: vec![],
    };
    let order = turns::simulate(&team, &[("A".to_string(), 61)]);
    assert_eq!(
        order.turns,
        [(12, "Enemy 1 (122)".to_string()), (24, "A".to_string())]
    );
    assert_eq!(order.cut, None);
}

#[test]
fn a_before_enemies_wave_needs_the_fastest_member_at_its_fastest_enemy() {
    // Sans ennemi simulé (le cas d'un ennemi avant tout le monde n'était pas un cut) : seule la
    // vague `before_enemies` (boss à 175) compte.
    let mut team = Team {
        name: "e".into(),
        members: vec![1, 2],
        preset: true,
        opens: 0,
        enemies: vec![],
        boosts: vec![],
    };
    assert!(turns::cut_free(&team, &[172, 170]));
    team.opens = 175;
    assert!(!turns::cut_free(&team, &[172, 170]));
    let speeds = [("A".to_string(), 170), ("B".to_string(), 172)];
    let order = turns::simulate(&team, &speeds);
    assert_eq!(order.cut.as_deref(), Some("an enemy at 175 SPD plays before B"));
    // À égalité, l'allié joue d'abord.
    assert!(turns::cut_free(&team, &[175, 120]));
    assert!(turns::cut_free(&team, &[120, 180]));
}

/// A boost B, mais C, plus avancé que B, joue entre les deux : le boost est décalé. La
/// simulation attend que B joue son tour boosté.
#[test]
fn delayed_boost_is_a_cut() {
    let team = Team {
        name: "e".into(),
        members: vec![1, 2, 3],
        preset: true,
        opens: 0,
        enemies: vec![],
        boosts: vec![Boost {
            booster: 1,
            target: Some(2),
        }],
    };
    let speeds = [
        ("A".to_string(), 200),
        ("B".to_string(), 10),
        ("C".to_string(), 190),
    ];
    let order = turns::simulate(&team, &speeds);
    // Tick 9 : B à 100 % + 0,7 %, C à 119,7 %.
    assert_eq!(
        order.turns,
        [(8, "A"), (9, "C"), (10, "B")].map(|(t, n)| (t, n.to_string()))
    );
    assert_eq!(
        order.cut.as_deref(),
        Some("A's boost delayed: C plays before B")
    );
    assert_eq!(order.trace.len(), 3);
    assert!(order.trace[0].ends_with("boost → B"), "{}", order.trace[0]);

    // B assez rapide pour passer devant C : pas de cut.
    let speeds = [
        ("A".to_string(), 200),
        ("B".to_string(), 100),
        ("C".to_string(), 190),
    ];
    let order = turns::simulate(&team, &speeds);
    assert_eq!(names(&order)[..2], ["A", "B"]);
    assert_eq!(order.cut, None);
}

/// Teon boost Teshar au dernier tour de la chaîne, Teshar a déjà joué, et l'ennemi passe juste
/// après : c'est un boost décalé, pas un cut « avant » un allié qui aurait déjà joué.
#[test]
fn enemy_after_the_chain_delays_the_boost() {
    let team = Team {
        name: "e".into(),
        members: vec![1, 2],
        preset: true,
        opens: 0,
        enemies: vec![190],
        boosts: vec![Boost {
            booster: 2,
            target: Some(1),
        }],
    };
    let speeds = [("Teshar".to_string(), 200), ("Teon".to_string(), 195)];
    let order = turns::simulate(&team, &speeds);
    // Tick 10 : Teshar à 28 % + 100 %, l'ennemi à 133 %.
    assert_eq!(
        order.turns,
        [
            (8, "Teshar"),
            (9, "Teon"),
            (10, "Enemy 1 (190)"),
            (11, "Teshar")
        ]
        .map(|(t, n)| (t, n.to_string()))
    );
    assert_eq!(
        order.cut.as_deref(),
        Some("Teon's boost delayed: Enemy 1 (190) plays before Teshar")
    );
}

/// Deux alliés qui se boostent l'un l'autre : les boosts donnés après la chaîne ne sont plus
/// dus, la simulation s'arrête.
#[test]
fn mutual_boosts_end_with_the_chain() {
    let team = Team {
        name: "e".into(),
        members: vec![1, 2],
        preset: true,
        opens: 0,
        enemies: vec![],
        boosts: vec![
            Boost {
                booster: 1,
                target: Some(2),
            },
            Boost {
                booster: 2,
                target: Some(1),
            },
        ],
    };
    let speeds = [("A".to_string(), 200), ("B".to_string(), 100)];
    let order = turns::simulate(&team, &speeds);
    assert_eq!(
        order.turns,
        [(8, "A"), (9, "B"), (10, "A")].map(|(t, n)| (t, n.to_string()))
    );
    assert_eq!(order.cut, None);
}
