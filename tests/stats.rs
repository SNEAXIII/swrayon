use swrayon::export::{Effect, Monster, Rune, Stat, Sub};
use swrayon::stats::{self, ATK, CR, HP, RES, SPD};

fn monster() -> Monster {
    Monster {
        unit_id: 1,
        master_id: 1,
        level: 40,
        stars: 6,
        element: 1,
        hp: 10000.0,
        atk: 800.0,
        def: 500.0,
        spd: 100.0,
        crit_rate: 15.0,
        crit_dmg: 50.0,
        res: 15.0,
        acc: 0.0,
        artifact_hp: 1500.0,
        artifact_atk: 0.0,
        artifact_def: 0.0,
    }
}

fn rune(slot: u8, set_id: u8, main: (Stat, f64), subs: &[(Stat, f64)]) -> Rune {
    Rune {
        id: slot as u64,
        slot,
        set_id,
        stars: 6,
        upgrade: 15,
        main: Effect {
            stat: main.0,
            value: main.1,
        },
        innate: None,
        subs: subs
            .iter()
            .map(|&(stat, value)| Sub {
                stat,
                value,
                gem: false,
                grind: 0.0,
            })
            .collect(),
        owner: None,
    }
}

/// 6 runes : slots 1-4 du set `four`, 5-6 Will ; slot 2 SPD, subs SPD 10 sur le slot 1.
fn build(four: u8) -> Vec<Rune> {
    vec![
        rune(1, four, (Stat::Atk, 160.0), &[(Stat::Spd, 10.0)]),
        rune(2, four, (Stat::Spd, 42.0), &[]),
        rune(3, four, (Stat::Def, 160.0), &[]),
        rune(4, four, (Stat::Cr, 58.0), &[]),
        rune(5, 15, (Stat::Hp, 2448.0), &[]),
        rune(6, 15, (Stat::AtkPct, 63.0), &[]),
    ]
}

#[test]
fn swift_build_with_spd_lead() {
    let m = monster();
    let runes = build(3);
    let refs: Vec<&Rune> = runes.iter().collect();
    assert_eq!(stats::active_sets(&refs), vec![3, 15]);
    let fiche = stats::fiche_stats(&m, &refs);
    assert_eq!(fiche[SPD], 100.0 + 52.0 + 25.0);
    assert_eq!(fiche[HP], 10000.0 + 2448.0 + 1500.0);
    assert_eq!(fiche[ATK], 800.0 * 1.63 + 160.0);
    let speed = stats::combat_speed(m.spd, 52.0, true, 24.0);
    assert!((speed - 201.0).abs() < 1e-9);
    assert!((speed - (fiche[SPD] + m.spd * 0.24)).abs() < 1e-9);
}

#[test]
fn tick_thresholds() {
    assert_eq!(stats::min_speed_for_ticks(5), 286);
    assert_eq!(stats::min_speed_for_ticks(6), 239);
    assert_eq!((stats::ticks(286.0), stats::ticks(285.0)), (5, 6));
    assert_eq!((stats::ticks(239.0), stats::ticks(238.0)), (6, 7));
}

#[test]
fn projects_a_plus_12_rune() {
    let mut r = rune(2, 3, (Stat::AtkPct, 51.0), &[]);
    r.upgrade = 12;
    assert_eq!(stats::projected_main(&r).value, 63.0);
    r.stars = 5;
    assert_eq!(stats::projected_main(&r).value, 51.0);
    r.main.stat = Stat::Spd;
    assert_eq!(stats::projected_main(&r).value, 39.0);
    r.stars = 4;
    assert_eq!(stats::projected_main(&r).value, 51.0);
    let m = monster();
    r.stars = 6;
    assert_eq!(stats::rune_stats(&m, &r)[SPD], 42.0);
}

#[test]
fn violent_build_has_no_fiche_bonus() {
    let m = monster();
    let runes = build(13);
    let refs: Vec<&Rune> = runes.iter().collect();
    let active = stats::active_sets(&refs);
    assert_eq!(active, vec![13, 15]);
    assert_eq!(stats::set_bonus(&m, &active), [0.0; 8]);
    // Additivité : fiche = base + artefacts + Σ apports des runes.
    let mut sum = stats::fiche_stats(&m, &[]);
    for r in &refs {
        for (s, v) in sum.iter_mut().zip(stats::rune_stats(&m, r)) {
            *s += v;
        }
    }
    assert_eq!(stats::fiche_stats(&m, &refs), sum);
    assert_eq!(sum[SPD], 152.0);
}

#[test]
fn res_roll_counts_zero_without_res_weight() {
    let m = monster();
    let weights = stats::stats_from_names([("SPD", 3.0), ("ATK", 1.0)]).unwrap();
    let res = rune(1, 1, (Stat::Atk, 0.0), &[(Stat::Res, 8.0)]);
    let delta = stats::rune_stats(&m, &res);
    assert_eq!(delta[RES], 8.0);
    assert_eq!(stats::score_gain(&m, &delta, &weights), 0.0);
    // Un roll moyen d'ATK% (6 %) pèse 0,75.
    let atk = rune(1, 1, (Stat::Atk, 0.0), &[(Stat::AtkPct, 6.0)]);
    let gain = stats::score_gain(&m, &stats::rune_stats(&m, &atk), &weights);
    assert!((gain - 0.75).abs() < 1e-9);
}

#[test]
fn score_and_efficiency() {
    let m = monster();
    let weights = stats::stats_from_names([("SPD", 3.0), ("CR", 2.0), ("ATK", 1.0)]).unwrap();
    // 5 rolls de SPD, 1 de CR, 1 d'ATK%, 1 de RES (sans poids) : le max d'une rune à main PV.
    let r = rune(
        1,
        1,
        (Stat::Hp, 2448.0),
        &[
            (Stat::Spd, 30.0),
            (Stat::Cr, 6.0),
            (Stat::AtkPct, 8.0),
            (Stat::Res, 8.0),
        ],
    );
    assert!((stats::efficiency(&m, &[&r], &weights) - 1.0).abs() < 1e-9);
    let fiche = stats::fiche_stats(&m, &[&r]);
    assert_eq!(fiche[CR], 21.0);
    // 3 × 5 + 2 × 1 + 1 × 1 ; PV (rune et artefact) sans poids.
    assert!((stats::score(&m, &fiche, &weights) - 18.0).abs() < 1e-9);
    assert!(stats::stats_from_names([("VIT", 1.0)]).is_err());
}
