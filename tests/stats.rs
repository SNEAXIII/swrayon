use swrayon::assign;
use swrayon::export::{Effect, Monster, Rune, Stat, Sub};
use swrayon::search::BuildCriteria;
use swrayon::stats::{self, Sheet};

fn bonus(spd_bonus_pct: f64) -> BuildCriteria {
    BuildCriteria {
        spd_bonus_pct,
        ..Default::default()
    }
}

fn monster() -> Monster {
    Monster {
        unit_id: 1,
        master_id: 1,
        level: 40,
        stars: 6,
        element: 1,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        artifact: [1500.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        skills: Vec::new(),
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
    assert_eq!(stats::active_sets(&refs, None), vec![3, 15]);
    let sheet = stats::sheet_stats(&m, &refs, None);
    assert_eq!(sheet[Sheet::Spd], 100.0 + 52.0 + 25.0);
    assert_eq!(sheet[Sheet::Hp], 10000.0 + 2448.0 + 1500.0);
    assert_eq!(sheet[Sheet::Atk], 800.0 * 1.63 + 160.0);
    // 100 × (1 + 25 % Swift + 24 % lead) + 52.
    let speed = assign::combat_speed(&m, &refs, &bonus(24.0));
    assert!((speed - 201.0).abs() < 1e-9);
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
    assert_eq!(stats::rune_stats(&m, &r)[Sheet::Spd], 42.0);
}

#[test]
fn violent_build_has_no_fiche_bonus() {
    let m = monster();
    let runes = build(13);
    let refs: Vec<&Rune> = runes.iter().collect();
    let active = stats::active_sets(&refs, None);
    assert_eq!(active, vec![13, 15]);
    assert_eq!(stats::set_bonus(&m, &active), [0.0; 8]);
    // Additivité : fiche = base + artefacts + Σ apports des runes.
    let mut sum = stats::sheet_stats(&m, &[], None);
    for r in &refs {
        for (s, v) in sum.iter_mut().zip(stats::rune_stats(&m, r)) {
            *s += v;
        }
    }
    assert_eq!(stats::sheet_stats(&m, &refs, None), sum);
    assert_eq!(sum[Sheet::Spd], 152.0);
}

#[test]
fn res_roll_counts_zero_without_res_weight() {
    let m = monster();
    let weights = stats::stats_from_names([("SPD", 3.0), ("ATK", 1.0)]).unwrap();
    let res = rune(1, 1, (Stat::Atk, 0.0), &[(Stat::Res, 8.0)]);
    let delta = stats::rune_stats(&m, &res);
    assert_eq!(delta[Sheet::Res], 8.0);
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
    let sheet = stats::sheet_stats(&m, &[&r], None);
    assert_eq!(sheet[Sheet::Cr], 21.0);
    // 3 × 5 + 2 × 1 + 1 × 1 ; PV (rune et artefact) sans poids.
    assert!((stats::score(&m, &sheet, &weights) - 18.0).abs() < 1e-9);
    assert!(stats::stats_from_names([("VIT", 1.0)]).is_err());
}

#[test]
fn intangible_completes_one_set() {
    let m = monster();
    let cd = stats::stats_from_names([("CD", 1.0)]).unwrap();
    let score = |s: &stats::Stats| stats::score_gain(&m, s, &cd);
    // 3 Rage + 1 Intangible + 2 Will : l'Intangible complète le Rage 4.
    let mut runes = build(5);
    runes[3].set_id = stats::INTANGIBLE;
    let refs: Vec<&Rune> = runes.iter().collect();
    let joker = stats::best_joker(&m, &refs, &[], score);
    assert_eq!(joker, Some(5));
    assert_eq!(stats::active_sets(&refs, joker), vec![5, 15]);
    assert_eq!(stats::sheet_stats(&m, &refs, joker)[Sheet::Cd], 50.0 + 40.0);
    // Une combinaison demandée l'emporte sur le score : avec 1 Will et 1 Energy, l'Intangible
    // complète le Will si les critères le veulent.
    let mut mixed = runes.clone();
    mixed[5].set_id = 1;
    let mixed: Vec<&Rune> = mixed.iter().collect();
    assert_eq!(stats::best_joker(&m, &mixed, &[], score), Some(5));
    assert_eq!(stats::best_joker(&m, &mixed, &[vec![15]], score), Some(15));

    // Un deuxième Intangible ne compte pas : 2 Rage + 2 Intangible ne font pas un Rage 4.
    runes[2].set_id = stats::INTANGIBLE;
    let refs: Vec<&Rune> = runes.iter().collect();
    assert_eq!(stats::active_sets(&refs, Some(5)), vec![15]);

    // Swift complété par l'Intangible : la vitesse de combat en tient compte.
    let mut runes = build(3);
    runes[3].set_id = stats::INTANGIBLE;
    let refs: Vec<&Rune> = runes.iter().collect();
    let c = BuildCriteria {
        weights: stats::stats_from_names([("SPD", 1.0)]).unwrap(),
        ..bonus(24.0)
    };
    // 100 × (1 + 25 % Swift + 24 % lead) + 52, comme un Swift 4 complet.
    assert_eq!(assign::combat_speed(&m, &refs, &c), 201.0);
}
