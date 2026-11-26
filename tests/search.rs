use swrayon::export::{self, Effect, Monster, Rune, Stat, Sub};
use swrayon::search::{self, Criteria, SearchOutcome};
use swrayon::stats::{self, Fiche, Stats};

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

/// Générateur pseudo-aléatoire déterministe (LCG), pour éviter une dépendance.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// 4 runes par slot, sets parmi Violent, Will, Swift, Energy, Blade, Rage et Intangible.
fn fixture(seed: u64) -> Vec<Rune> {
    use Stat::*;
    let mut rng = Lcg(seed);
    let sets = [13, 15, 3, 1, 4, 5, stats::INTANGIBLE];
    let flex = [HpPct, AtkPct, DefPct, Spd, Cr, Cd, Res, Acc];
    let subs = [Hp, HpPct, Atk, AtkPct, Def, DefPct, Spd, Cr, Cd, Res, Acc];
    let mut out = Vec::new();
    for slot in 1..=6u8 {
        for j in 0..4 {
            let main = match slot {
                1 => Atk,
                3 => Def,
                5 => Hp,
                _ => flex[rng.next(flex.len())],
            };
            let subs = (0..4)
                .map(|_| Sub {
                    stat: subs[rng.next(subs.len())],
                    value: 4.0 + rng.next(20) as f64,
                    gem: false,
                    grind: 0.0,
                })
                .collect();
            out.push(Rune {
                id: slot as u64 * 10 + j,
                slot,
                set_id: sets[rng.next(sets.len())],
                stars: 6,
                upgrade: 12 + rng.next(4) as u8,
                main: Effect {
                    stat: main,
                    value: 0.0,
                },
                innate: None,
                subs,
                owner: None,
            });
        }
    }
    out
}

/// Stat de fiche ; pour `SPD`, la vitesse de combat arrondie.
fn value(m: &Monster, fiche: &Stats, c: &Criteria, f: Fiche) -> f64 {
    if f == Fiche::Spd {
        stats::ceil_speed(fiche[f] + m.base[Fiche::Spd] * c.spd_bonus_pct / 100.0)
    } else {
        fiche[f]
    }
}

/// Choix de l'Intangible : comme la recherche, sur le score (`None`) ou sur une stat (relances
/// par minimum).
fn joker(m: &Monster, build: &[&Rune], c: &Criteria, obj: Option<Fiche>) -> Option<u8> {
    match obj {
        None => search::joker(m, build, c),
        Some(f) => stats::best_joker(m, build, &c.sets, |s| s[f]),
    }
}

/// Le build respecte-t-il les critères ? `with_min = false` ignore les minimums.
fn valid(m: &Monster, build: &[&Rune], c: &Criteria, with_min: bool, obj: Option<Fiche>) -> bool {
    if build
        .iter()
        .filter(|r| r.set_id == stats::INTANGIBLE)
        .count()
        > 1
    {
        return false;
    }
    let joker = joker(m, build, c, obj);
    let mains = [(2, &c.slot2), (4, &c.slot4), (6, &c.slot6)];
    if build.iter().any(|r| {
        mains
            .iter()
            .any(|(s, f)| r.slot == *s && !f.is_empty() && !f.contains(&r.main.stat))
    }) {
        return false;
    }
    let active = stats::active_sets(build, joker);
    let combo_ok = |combo: &Vec<u8>| {
        combo.iter().all(|s| {
            let want = combo.iter().filter(|x| *x == s).count();
            active.iter().filter(|x| *x == s).count() >= want
        })
    };
    if !c.sets.is_empty() && !c.sets.iter().any(combo_ok) {
        return false;
    }
    let fiche = stats::fiche_stats(m, build, joker);
    Fiche::ALL.into_iter().all(|f| {
        let v = value(m, &fiche, c, f);
        (!with_min || c.min[f].is_none_or(|lo| v >= lo - 1e-9))
            && c.max[f].is_none_or(|hi| v <= hi + 1e-9)
    })
}

/// Recherche exhaustive naïve : appelle `f` sur chaque build valide (minimums selon `with_min`)
/// et sa fiche, l'Intangible choisi selon `obj` (voir `joker`).
fn brute(
    runes: &[Rune],
    m: &Monster,
    c: &Criteria,
    with_min: bool,
    obj: Option<Fiche>,
    mut f: impl FnMut(&[&Rune], Stats),
) {
    let by_slot: Vec<Vec<&Rune>> = (1..=6)
        .map(|s| runes.iter().filter(|r| r.slot == s).collect())
        .collect();
    let mut idx = [0usize; 6];
    loop {
        let build: Vec<&Rune> = (0..6).map(|k| by_slot[k][idx[k]]).collect();
        if valid(m, &build, c, with_min, obj) {
            f(
                &build,
                stats::fiche_stats(m, &build, joker(m, &build, c, obj)),
            );
        }
        let mut k = 0;
        while k < 6 {
            idx[k] += 1;
            if idx[k] < by_slot[k].len() {
                break;
            }
            idx[k] = 0;
            k += 1;
        }
        if k == 6 {
            return;
        }
    }
}

fn criteria_cases() -> Vec<Criteria> {
    let w =
        stats::stats_from_names([("SPD", 3.0), ("CR", 1.0), ("CD", 1.0), ("ATK", 1.0)]).unwrap();
    let mut min_cr = [None; 8];
    min_cr[Fiche::Cr] = Some(60.0);
    let mut min_spd_hp = [None; 8];
    min_spd_hp[Fiche::Spd] = Some(175.0);
    min_spd_hp[Fiche::Hp] = Some(14000.0);
    let mut max_spd = [None; 8];
    max_spd[Fiche::Spd] = Some(200.0);
    let mut min_spd_cd = [None; 8];
    min_spd_cd[Fiche::Spd] = Some(150.0);
    min_spd_cd[Fiche::Cd] = Some(110.0);
    // Bornes fractionnaires (min/max de fiche plus un lead), avec 24,5 % de bonus : les vitesses
    // tombent sur x,5. Max 200,6 : 200,5 ne passe pas (201). Min 155,6 sans poids SPD, pour qu'il
    // morde : 155,5 passe (156).
    let mut crossed = [None; 8];
    crossed[Fiche::Spd] = Some(210.0);
    let mut max_frac = [None; 8];
    max_frac[Fiche::Spd] = Some(200.6);
    let mut min_frac = [None; 8];
    min_frac[Fiche::Spd] = Some(155.6);
    vec![
        Criteria {
            weights: w,
            max: max_frac,
            spd_bonus_pct: 24.5,
            ..Default::default()
        },
        Criteria {
            weights: stats::stats_from_names([("HP", 1.0), ("CD", 1.0)]).unwrap(),
            min: min_frac,
            spd_bonus_pct: 24.5,
            ..Default::default()
        },
        Criteria {
            weights: w,
            ..Default::default()
        },
        Criteria {
            sets: vec![vec![13, 15], vec![3, 15]],
            slot2: vec![Stat::Spd, Stat::AtkPct],
            weights: w,
            min: min_cr,
            ..Default::default()
        },
        Criteria {
            sets: vec![vec![3]],
            weights: w,
            min: min_spd_hp,
            max: max_spd,
            spd_bonus_pct: 24.5, // vitesse fractionnaire avant arrondi
            ..Default::default()
        },
        Criteria {
            sets: vec![vec![1, 4]],
            slot4: vec![Stat::Cd, Stat::Cr],
            weights: stats::stats_from_names([("HP", 1.0), ("CD", -0.5)]).unwrap(),
            min: min_cr,
            ..Default::default()
        },
        Criteria {
            weights: w,
            min: min_spd_cd,
            max: max_spd,
            ..Default::default()
        },
        Criteria {
            sets: vec![vec![1, 1, 1], vec![5]],
            weights: w,
            ..Default::default()
        },
        // Minimum au-dessus du maximum (speed tunes contradictoires) : Impossible, avec le max
        // atteignable sous le plafond.
        Criteria {
            weights: w,
            min: crossed,
            max: max_spd,
            spd_bonus_pct: 24.5,
            ..Default::default()
        },
    ]
}

#[test]
fn matches_brute_force() {
    let m = monster();
    let (mut found, mut impossible, mut jokers) = (0, 0, 0);
    for seed in 0..40 {
        let runes = fixture(seed);
        let pool: Vec<&Rune> = runes.iter().collect();
        for c in criteria_cases() {
            let mut best: Option<f64> = None;
            brute(&runes, &m, &c, true, None, |_, fiche| {
                let s = stats::score(&m, &fiche, &c.weights);
                best = Some(best.map_or(s, |x: f64| x.max(s)));
            });
            match (search::best_build(&m, &pool, &c), best) {
                (SearchOutcome::Found { runes: ids, score }, Some(expected)) => {
                    found += 1;
                    assert!(
                        (score - expected).abs() < 1e-9,
                        "seed {seed}: {score} vs {expected}"
                    );
                    let build: Vec<&Rune> = ids
                        .iter()
                        .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
                        .collect();
                    assert!(
                        valid(&m, &build, &c, true, None),
                        "seed {seed}: build invalide"
                    );
                    if search::joker(&m, &build, &c).is_some() {
                        jokers += 1;
                    }
                }
                (SearchOutcome::Impossible { blocking }, None) => {
                    impossible += 1;
                    for (name, requested, max) in blocking {
                        let f = Fiche::from_name(name).unwrap();
                        assert_eq!(c.min[f], Some(requested));
                        let mut expected = f64::MIN;
                        brute(&runes, &m, &c, false, Some(f), |_, fiche| {
                            expected = expected.max(value(&m, &fiche, &c, f));
                        });
                        assert!(
                            (max - expected).abs() < 1e-9,
                            "seed {seed} {name}: {max} vs {expected}"
                        );
                    }
                }
                (SearchOutcome::NoBuild { .. }, None) => {
                    let mut any = false;
                    brute(&runes, &m, &c, false, None, |_, _| any = true);
                    assert!(!any, "seed {seed}: NoBuild alors qu'un build existe");
                }
                (got, expected) => panic!("seed {seed}: {got:?} vs {expected:?}"),
            }
        }
    }
    // Les cas couvrent bien les deux issues, et des builds avec un Intangible.
    assert!(
        found > 20 && impossible > 5 && jokers > 5,
        "found {found}, impossible {impossible}, jokers {jokers}"
    );
}

/// `Builds` rend tous les builds valides, une fois chacun, par score décroissant, sur plusieurs
/// paquets (4 096 builds possibles, premier paquet de 16).
#[test]
fn builds_enumerates_every_valid_build_by_score() {
    let m = monster();
    let mut total = 0;
    for seed in 0..10 {
        let runes = fixture(seed);
        let pool: Vec<&Rune> = runes.iter().collect();
        for c in criteria_cases() {
            let mut expected = std::collections::HashSet::new();
            brute(&runes, &m, &c, true, None, |b, _| {
                let mut ids: Vec<u64> = b.iter().map(|r| r.id).collect();
                ids.sort();
                expected.insert(ids);
            });
            let mut last = f64::INFINITY;
            let mut seen = std::collections::HashSet::new();
            for ids in search::Builds::new(&m, &pool, &c) {
                let build: Vec<&Rune> = ids
                    .iter()
                    .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
                    .collect();
                let s = stats::score(&m, &search::fiche(&m, &build, &c), &c.weights);
                assert!(s <= last + 1e-9, "seed {seed}: {s} après {last}");
                last = s;
                let mut sorted = ids.to_vec();
                sorted.sort();
                assert!(expected.contains(&sorted), "seed {seed}: build invalide");
                assert!(seen.insert(sorted), "seed {seed}: build en double");
            }
            assert_eq!(seen.len(), expected.len(), "seed {seed}");
            total += seen.len();
        }
    }
    assert!(total > 1000, "{total}");
}

#[test]
fn respects_sets_and_reports_max_speed() {
    let m = monster();
    let runes = fixture(13);
    let pool: Vec<&Rune> = runes.iter().collect();
    let mut c = Criteria {
        sets: vec![vec![13, 15]],
        weights: stats::stats_from_names([("CD", 1.0)]).unwrap(),
        ..Default::default()
    };
    let SearchOutcome::Found { runes: ids, .. } = search::best_build(&m, &pool, &c) else {
        panic!("Violent/Will attendu sur cette fixture");
    };
    let build: Vec<&Rune> = ids
        .iter()
        .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
        .collect();
    assert_eq!(
        stats::active_sets(&build, search::joker(&m, &build, &c)),
        vec![13, 15]
    );

    let mut max_spd = f64::MIN;
    brute(&runes, &m, &c, false, Some(Fiche::Spd), |_, fiche| {
        max_spd = max_spd.max(fiche[Fiche::Spd]);
    });
    c.min[Fiche::Spd] = Some(max_spd + 1.0);
    c.min[Fiche::Cd] = Some(0.0);
    assert_eq!(
        search::best_build(&m, &pool, &c),
        SearchOutcome::Impossible {
            blocking: vec![("SPD", max_spd + 1.0, max_spd)]
        }
    );
}

#[test]
fn empty_slot_is_no_build() {
    let m = monster();
    let runes: Vec<Rune> = fixture(3).into_iter().filter(|r| r.slot != 2).collect();
    let pool: Vec<&Rune> = runes.iter().collect();
    let outcome = search::best_build(&m, &pool, &Criteria::default());
    assert_eq!(
        outcome,
        SearchOutcome::NoBuild {
            reason: "aucune rune ne convient en slot 2".into()
        }
    );
    assert_eq!(Stat::from_name("ATK%"), Some(Stat::AtkPct));
    assert_eq!(Stat::from_name("VIT"), None);
}

#[test]
#[ignore]
fn real_export_benchmark() {
    let Some(path) = std::fs::read_dir("data").ok().and_then(|d| {
        d.filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|e| e == "json") && !p.ends_with("bestiary.json"))
    }) else {
        eprintln!("pas d'export dans data/, test sauté");
        return;
    };
    let account = export::load(&path).unwrap();
    let pool: Vec<&Rune> = account.runes.iter().filter(|r| r.upgrade >= 12).collect();
    let m = account
        .monsters
        .iter()
        .find(|m| m.stars == 6 && m.level == 40)
        .unwrap();
    let mut c = Criteria {
        sets: vec![vec![13, 15]],
        slot2: vec![Stat::Spd],
        weights: stats::stats_from_names([("SPD", 3.0), ("CR", 1.0), ("CD", 1.0), ("ATK", 1.0)])
            .unwrap(),
        ..Default::default()
    };
    c.min[Fiche::Cr] = Some(70.0);
    let start = std::time::Instant::now();
    let outcome = search::best_build(m, &pool, &c);
    let elapsed = start.elapsed();
    println!(
        "monstre {} ({} runes) : {outcome:?} en {elapsed:?}",
        m.master_id,
        pool.len()
    );
    if let SearchOutcome::Found { runes: ids, .. } = &outcome {
        let build: Vec<&Rune> = ids
            .iter()
            .map(|id| pool.iter().copied().find(|r| r.id == *id).unwrap())
            .collect();
        let fiche = search::fiche(m, &build, &c);
        println!(
            "fiche : SPD {:.0}, CR {:.0}, CD {:.0}, ATK {:.0}",
            fiche[Fiche::Spd],
            fiche[Fiche::Cr],
            fiche[Fiche::Cd],
            fiche[Fiche::Atk]
        );
    }
    assert!(elapsed.as_secs_f64() < 5.0, "trop lent : {elapsed:?}");

    // Pire cas indicatif : sets et main stats libres.
    let free = Criteria {
        weights: c.weights,
        min: c.min,
        ..Default::default()
    };
    let start = std::time::Instant::now();
    let outcome = search::best_build(m, &pool, &free);
    println!("sets libres : {outcome:?} en {:?}", start.elapsed());
}

/// Entre builds à égalité, la recherche rend toujours le premier dans l'ordre d'exploration :
/// slots dans l'ordre (ici tous de 4 runes), runes par objectif décroissant puis ordre du pool.
/// Le filtre de dominance et les threads n'y changent rien.
#[test]
fn ties_resolve_to_the_first_build_in_order() {
    let m = monster();
    let mut max_spd = [None; 8];
    max_spd[Fiche::Spd] = Some(150.0);
    let c = Criteria {
        weights: stats::stats_from_names([("SPD", 1.0)]).unwrap(),
        max: max_spd,
        ..Default::default()
    };
    let mut tied = 0;
    for seed in 0..40 {
        let runes = fixture(seed);
        let pool: Vec<&Rune> = runes.iter().collect();
        // Rang de chaque rune dans son slot, comme la recherche les trie.
        let rank = |r: &Rune| {
            let mut slot: Vec<&Rune> = runes.iter().filter(|x| x.slot == r.slot).collect();
            let value = |x: &Rune| stats::score_gain(&m, &stats::rune_stats(&m, x), &c.weights);
            slot.sort_by(|a, b| value(b).total_cmp(&value(a)));
            slot.iter().position(|x| x.id == r.id).unwrap()
        };
        let mut best: Option<(f64, Vec<usize>, Vec<u64>)> = None;
        let mut count = 0;
        brute(&runes, &m, &c, true, None, |build, fiche| {
            let s = stats::score(&m, &fiche, &c.weights);
            let key: Vec<usize> = build.iter().map(|r| rank(r)).collect();
            let ids = build.iter().map(|r| r.id).collect();
            match &best {
                Some((b, _, _)) if s < b - 1e-9 => {}
                Some((b, k, _)) if s <= b + 1e-9 => {
                    count += 1;
                    if key < *k {
                        best = Some((*b, key, ids));
                    }
                }
                _ => {
                    count = 1;
                    best = Some((s, key, ids));
                }
            }
        });
        let Some((_, _, expected)) = best else {
            continue;
        };
        if count > 1 {
            tied += 1;
        }
        for _ in 0..5 {
            let SearchOutcome::Found { runes: ids, .. } = search::best_build(&m, &pool, &c) else {
                panic!("seed {seed} : build attendu");
            };
            assert_eq!(ids.to_vec(), expected, "seed {seed}");
        }
    }
    assert!(tied > 10, "seulement {tied} cas à égalité");
}
