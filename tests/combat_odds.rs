use swrayon::combat::effects::landing_chance;
use swrayon::combat::{
    CombatPlan, Fighter, PlannedTurn, Target, WavePlan, WaveStatus, normal_cdf, odds, percent,
    replay, simulate,
};
use swrayon::dungeons::{Enemy, Floor};
use swrayon::skills::{Skill, Skills};

/// S1 à 1 coup, 3 × ATK, avec ces effets (JSON du cache).
fn s1(effects: serde_json::Value) -> Skill {
    serde_json::from_value(serde_json::json!({
        "com2us_id": 70001, "name": "Strike", "slot": 1, "passive": false, "hits": 1,
        "multiplier_formula": "3*{ATK}", "multiplier_formula_raw": [["ATK", "*", 3.0]],
        "upgrades": [], "id": 1, "cooltime": null, "aoe": false, "effects": effects
    }))
    .expect("skill JSON")
}

/// DEF↓ 2 tours à `chance` % sur la cible.
fn def_break(chance: f64, note: &str) -> serde_json::Value {
    serde_json::json!([{"name": "Decrease DEF", "chance": chance, "quantity": 2.0,
        "single_target": true, "aoe": false, "self_effect": false, "all": false,
        "on_death": false, "note": note}])
}

fn hero(name: &str, position: usize, master_id: u32, skill: Skill) -> Fighter {
    Fighter {
        name: name.into(),
        position,
        element: "Water".into(),
        max_hp: 10_000,
        hp: 10_000,
        atk: 2_000,
        def: 500,
        speed: 300 - 10 * position as u32,
        crit_rate: 100.0,
        crit_dmg: 50.0,
        master_id,
        skills: vec![(skill, 1)],
        ..Default::default()
    }
}

/// Kuhn, lent (il ne joue pas avant la fin de la séquence), DEF 1 000, RES `res`.
fn kuhn(hp: u32, res: u32) -> Enemy {
    Enemy {
        name: "Kuhn".into(),
        hp,
        def: 1_000,
        spd: 1,
        res,
        element: "Fire".into(),
        ..Default::default()
    }
}

fn turn(actor: usize) -> PlannedTurn {
    PlannedTurn {
        actor,
        slot: Some(1),
        target: Target::Enemy(0),
        hp: None,
        no_kill: false,
        with: None,
    }
}

fn plan(sequence: Vec<PlannedTurn>, members: usize) -> CombatPlan {
    CombatPlan {
        tank: None,
        priorities: vec![vec![]; members],
        waves: vec![WavePlan {
            wave: 1,
            one_shot: true,
            objective: vec![0],
            sequence: Some(sequence),
        }],
        low_hp: 30.0,
    }
}

fn floor(enemy: Enemy) -> Floor {
    Floor {
        name: "Test B1".into(),
        waves: vec![vec![enemy]],
    }
}

/// chance × (1 − max(RES − ACC, 15 %)) ; sans jet de résistance, la chance seule.
#[test]
fn landing_chance_follows_the_resistance_rule() {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
    assert!(close(landing_chance(100.0, true, 54.0, 39.0), 0.85));
    assert!(close(landing_chance(100.0, true, 30.0, 0.0), 0.70));
    assert!(close(landing_chance(50.0, true, 0.0, 0.0), 0.425));
    assert!(close(landing_chance(75.0, false, 90.0, 0.0), 0.75));
    assert_eq!(landing_chance(100.0, true, 200.0, 0.0), 0.0);
}

/// Deux S1 : le second tue Kuhn seulement si la DEF↓ du premier est passée (70 % à RES 30).
/// La branche « posée » tue au second tour (le second jet n'a plus de cible) ; la branche
/// « résistée » rate, que le second jet passe ou non : 3 scénarios.
#[test]
fn a_resisted_def_break_is_a_failed_scenario_with_its_probability() {
    let allies = [hero("Hero", 0, 0, s1(def_break(100.0, "")))];
    let p = plan(vec![turn(0), turn(0)], 1);
    let skills = Skills(vec![]);
    // Les dégâts des deux coups, DEF↓ posée, sur un Kuhn qui ne meurt pas.
    let probe = simulate(&p, &allies, &floor(kuhn(10_000_000, 30)), &skills);
    let dealt: u32 = probe.waves[0].turns.iter().map(|t| t.hits[0].damage).sum();
    // 1 000 PV de marge, très au-delà de la variance : seule la DEF↓ décide.
    let f = floor(kuhn(dealt - 1_000, 30));
    assert_eq!(simulate(&p, &allies, &f, &skills).failure(), None);

    let o = odds(&p, &allies, &f, &skills, 100);
    assert_eq!(o.scenarios, 3);
    assert_eq!(o.unexplored, 0.0);
    assert!((o.success - 0.7).abs() < 1e-9, "{}", o.success);
    assert_eq!(o.waves.len(), 1);
    assert!((o.waves[0].1 - 0.7).abs() < 1e-9);
    assert_eq!(o.failed_count, 2);
    let probs: Vec<f64> = o.failed.iter().map(|s| s.probability).collect();
    assert!(
        (probs[0] - 0.21).abs() < 1e-9 && (probs[1] - 0.09).abs() < 1e-9,
        "{probs:?}"
    );
    assert_eq!(
        o.failed[1].grouped_events(),
        ["Hero: DEF↓ on Kuhn resisted ×2"]
    );
    // La cause : la DEF↓ résistée arrive 30 % du temps, et l'étage rate alors à coup sûr.
    assert_eq!(o.causes.len(), 1);
    assert_eq!(o.causes[0].event, "Hero: DEF↓ on Kuhn resisted");
    assert!((o.causes[0].probability - 0.3).abs() < 1e-9);
    assert!((o.causes[0].failure - 1.0).abs() < 1e-9);
    assert_eq!(o.summary(), "Floor cleared 70 % (wave 1: 70 %)");

    // Rejouer un scénario raté donne le même verdict, avec la résistance sur la carte.
    let run = replay(&p, &allies, &f, &skills, &o.failed[0].path);
    assert!(matches!(run.waves[0].status, WaveStatus::Failed(_)));
    assert!(
        run.waves[0].turns[0]
            .warnings
            .iter()
            .any(|w| w == "Hero: DEF↓ on Kuhn resisted")
    );
}

/// Un effet « Guaranteed » et une précision qui couvre la RES ne font aucun aléa (plancher de
/// 15 % sauf sans jet) ; l'ACC de fiche réduit la résistance.
#[test]
fn guaranteed_effects_have_no_random_event_and_accuracy_counts() {
    let p = plan(vec![turn(0), turn(0)], 1);
    let skills = Skills(vec![]);
    let f = floor(kuhn(10_000_000, 30));
    let sure = [hero("Hero", 0, 0, s1(def_break(100.0, "Guaranteed")))];
    let o = odds(&p, &sure, &f, &skills, 100);
    assert_eq!(o.scenarios, 1);
    // ACC 15 contre RES 30 : résistance 15 %, chaque jet passe à 85 %.
    let mut accurate = hero("Hero", 0, 0, s1(def_break(100.0, "")));
    accurate.accuracy = 15.0;
    let o = odds(&p, &[accurate], &f, &skills, 100);
    assert_eq!(o.scenarios, 4);
    let worst = o.failed.iter().map(|s| s.probability).fold(1.0, f64::min);
    assert!((worst - 0.15 * 0.15).abs() < 1e-9, "{worst}");
}

/// Shaina (Chakram Dancer Feu) donne +25 % d'ACC à elle-même dans le simulateur : contre RES 40,
/// sa DEF↓ passe à 85 %.
#[test]
fn shaina_precision_raises_the_landing_chance() {
    let shaina = hero("Shaina", 0, 21912, s1(def_break(100.0, "")));
    let p = plan(vec![turn(0)], 1);
    let o = odds(
        &p,
        &[shaina],
        &floor(kuhn(10_000_000, 40)),
        &Skills(vec![]),
        100,
    );
    assert_eq!(o.scenarios, 2);
    let resisted = o
        .failed
        .iter()
        .find(|s| !s.events.is_empty())
        .expect("resisted");
    assert!(
        (resisted.probability - 0.15).abs() < 1e-9,
        "{}",
        resisted.probability
    );
}

/// « 1 Chakram Dancer » avec deux Chakram Dancers dans l'équipe : chacun vient une fois sur
/// deux ; le dé fixe garde le premier.
#[test]
fn co_op_partners_are_drawn_at_random() {
    let ally_attack = serde_json::json!([{"name": "Ally Attack", "chance": 100.0,
        "quantity": 1.0, "single_target": true, "aoe": false, "self_effect": true,
        "all": false, "on_death": false, "note": "1 Chakram Dancer"}]);
    let caller = hero("Sabrina", 0, 22011, s1(ally_attack));
    let talia = hero("Talia", 1, 21911, s1(serde_json::json!([])));
    let other = hero("Other", 2, 21913, s1(serde_json::json!([])));
    let allies = [caller, talia, other];
    let p = plan(vec![turn(0)], 3);
    let f = floor(kuhn(10_000_000, 0));
    let skills = Skills(vec![]);
    let fixed = simulate(&p, &allies, &f, &skills);
    assert_eq!(fixed.waves[0].turns[0].together[0].ally_name, "Talia");
    let o = odds(&p, &allies, &f, &skills, 100);
    assert_eq!(o.scenarios, 2);
    let mut events: Vec<String> = o.failed.iter().flat_map(|s| s.events.clone()).collect();
    events.sort();
    assert_eq!(
        events,
        ["Sabrina's Strike with Other", "Sabrina's Strike with Talia"]
    );
    assert!(o.failed.iter().all(|s| (s.probability - 0.5).abs() < 1e-9));
}

/// Le plafond arrête l'arbre et compte le reste comme non exploré.
#[test]
fn the_cap_leaves_the_rest_unexplored() {
    let allies = [hero("Hero", 0, 0, s1(def_break(100.0, "")))];
    let p = plan(vec![turn(0), turn(0), turn(0)], 1);
    let o = odds(
        &p,
        &allies,
        &floor(kuhn(10_000_000, 30)),
        &Skills(vec![]),
        3,
    );
    assert_eq!(o.scenarios, 3);
    assert!(o.unexplored > 0.0 && o.unexplored < 1.0);
    assert!(o.summary().contains("not explored"));
}

#[test]
fn percent_is_short() {
    assert_eq!(percent(0.9775), "97.75 %");
    assert_eq!(percent(1.0), "100 %");
    assert_eq!(percent(0.00001), "< 0.01 %");
    assert_eq!(percent(0.0), "0 %");
}

/// Un seul coup, sans effet : la marge (dégâts moyens − PV) et l'écart type de la variance
/// donnent la probabilité de tuer, Φ(marge / écart type). Une marge d'un écart type : 84 %.
#[test]
fn damage_rolls_turn_a_thin_margin_into_a_probability() {
    let allies = [hero("Hero", 0, 0, s1(serde_json::json!([])))];
    let p = plan(vec![turn(0)], 1);
    let skills = Skills(vec![]);
    let probe = simulate(&p, &allies, &floor(kuhn(10_000_000, 0)), &skills);
    let dealt = probe.waves[0].turns[0].hits[0].damage;
    let sigma = probe.waves[0].margins[0].sigma;
    // 2,8 % / √6 des dégâts du skill (pas de dégâts en plus ici).
    assert!(
        (sigma / f64::from(dealt) - 0.028 / 6f64.sqrt()).abs() < 1e-4,
        "{sigma}"
    );
    let margin = sigma.round() as u32;
    let f = floor(kuhn(dealt - margin, 0));
    let run = simulate(&p, &allies, &f, &skills);
    assert_eq!(run.waves[0].margins[0].margin, f64::from(margin));
    let o = odds(&p, &allies, &f, &skills, 100);
    assert_eq!(o.scenarios, 1);
    let expected = normal_cdf(f64::from(margin) / sigma);
    assert!(
        (o.success - expected).abs() < 1e-9,
        "{} vs {expected}",
        o.success
    );
    assert!((o.success - 0.8413).abs() < 0.01);
    assert_eq!(o.failed.len(), 1);
    assert!(
        o.failed[0].text().contains("low damage rolls: Kuhn +"),
        "{}",
        o.failed[0].text()
    );
}

#[test]
fn normal_cdf_is_accurate() {
    assert!((normal_cdf(0.0) - 0.5).abs() < 1e-7);
    assert!((normal_cdf(1.0) - 0.841_344_746).abs() < 1e-7);
    assert!((normal_cdf(-2.0) - 0.022_750_132).abs() < 1e-8);
    let tail = normal_cdf(-6.0);
    assert!((tail / 9.865_876e-10 - 1.0).abs() < 1e-5, "{tail}");
}
