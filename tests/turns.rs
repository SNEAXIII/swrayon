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
        artifact: [0.0; 8],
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
    };
    let c = swrayon::search::Criteria {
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
            (12, "Ennemi 1 (169)"),
            (13, "Luna"),
            (14, "Homunculus"),
        ]
        .map(|(t, n)| (t, n.to_string()))
    );
    assert_eq!(
        order.cut.as_deref(),
        Some("tick 12 : Ennemi 1 (169) joue avant Homunculus")
    );
}

#[test]
fn slow_enemy_does_not_cut() {
    let order = turns::simulate(&gac_team(vec![90]), &gac_speeds());
    assert_eq!(order.cut, None);
    assert_eq!(names(&order).last(), Some(&"Homunculus"));
    assert!(!names(&order).contains(&"Ennemi 1 (90)"));
}

#[test]
fn ties_go_to_allies_then_position() {
    let team = Team {
        name: "e".into(),
        members: vec![1, 2],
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
        enemies: vec![122],
        boosts: vec![],
    };
    let order = turns::simulate(&team, &[("A".to_string(), 61)]);
    assert_eq!(
        order.turns,
        [(12, "Ennemi 1 (122)".to_string()), (24, "A".to_string())]
    );
    assert_eq!(order.cut, None);
}
