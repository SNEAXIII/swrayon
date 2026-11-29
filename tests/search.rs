use swrayon::derived::{DamageSkill, Derived};
use swrayon::export::{self, Effect, Monster, Rune, Stat, Sub};
use swrayon::search::{self, BuildCriteria, SearchOutcome};
use swrayon::skills::Skills;
use swrayon::stats::{self, Sheet, Stats};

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
fn value(m: &Monster, sheet: &Stats, c: &BuildCriteria, f: Sheet) -> f64 {
    if f == Sheet::Spd {
        stats::ceil_speed(sheet[f] + m.base[Sheet::Spd] * c.spd_bonus_pct / 100.0)
    } else {
        sheet[f]
    }
}

/// Ce que choisit l'Intangible : l'objectif de la recherche, ou la stat d'une relance par minimum.
#[derive(Clone, Copy)]
enum Goal {
    Score,
    Stat(Sheet),
    Derived(Derived),
}

/// Vitesse de combat et stats dérivées d'une fiche.
fn derived_values(m: &Monster, sheet: &Stats, c: &BuildCriteria) -> [f64; 3] {
    c.derived.values(m, sheet, value(m, sheet, c, Sheet::Spd))
}

/// Choix de l'Intangible : comme la recherche, sur le score ou sur la stat relancée.
fn joker(m: &Monster, build: &[&Rune], c: &BuildCriteria, obj: Goal) -> Option<u8> {
    match obj {
        Goal::Score => search::intangible_set(m, build, c),
        Goal::Stat(f) => stats::best_joker(m, build, &c.sets, |s| s[f]),
        Goal::Derived(d) => {
            // Fiche sans bonus de set, plus ceux du choix.
            let mut bare = stats::sheet_stats(m, &[], None);
            for r in build {
                for (b, x) in bare.iter_mut().zip(stats::rune_stats(m, r)) {
                    *b += x;
                }
            }
            stats::best_joker(m, build, &c.sets, |s| {
                let sheet: Stats = std::array::from_fn(|i| bare[i] + s[i]);
                derived_values(m, &sheet, c)[d as usize]
            })
        }
    }
}

/// Le build respecte-t-il les critères ? `with_min = false` ignore les minimums.
fn valid(m: &Monster, build: &[&Rune], c: &BuildCriteria, with_min: bool, obj: Goal) -> bool {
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
    let sheet = stats::sheet_stats(m, build, joker);
    // `DMG` sans skill : minimum ignoré.
    let derived = derived_values(m, &sheet, c);
    let derived_ok = Derived::ALL.into_iter().all(|d| {
        let i = d as usize;
        (d == Derived::Dmg && c.derived.skill.is_none())
            || c.derived.min[i].is_none_or(|lo| derived[i] >= lo - 1e-9)
    });
    (!with_min || derived_ok)
        && Sheet::ALL.into_iter().all(|f| {
            let v = value(m, &sheet, c, f);
            (!with_min || c.min[f].is_none_or(|lo| v >= lo - 1e-9))
                && c.max[f].is_none_or(|hi| v <= hi + 1e-9)
        })
}

/// Recherche exhaustive naïve : appelle `f` sur chaque build valide (minimums selon `with_min`)
/// et sa fiche, l'Intangible choisi selon `obj` (voir `joker`).
fn brute(
    runes: &[Rune],
    m: &Monster,
    c: &BuildCriteria,
    with_min: bool,
    obj: Goal,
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
                stats::sheet_stats(m, &build, joker(m, &build, c, obj)),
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

fn criteria_cases() -> Vec<BuildCriteria> {
    let w =
        stats::stats_from_names([("SPD", 3.0), ("CR", 1.0), ("CD", 1.0), ("ATK", 1.0)]).unwrap();
    let mut min_cr = [None; 8];
    min_cr[Sheet::Cr] = Some(60.0);
    let mut min_spd_hp = [None; 8];
    min_spd_hp[Sheet::Spd] = Some(175.0);
    min_spd_hp[Sheet::Hp] = Some(14000.0);
    let mut max_spd = [None; 8];
    max_spd[Sheet::Spd] = Some(200.0);
    let mut min_spd_cd = [None; 8];
    min_spd_cd[Sheet::Spd] = Some(150.0);
    min_spd_cd[Sheet::Cd] = Some(110.0);
    // Bornes fractionnaires (min/max de fiche plus un lead), avec 24,5 % de bonus : les vitesses
    // tombent sur x,5. Max 200,6 : 200,5 ne passe pas (201). Min 155,6 sans poids SPD, pour qu'il
    // morde : 155,5 passe (156).
    let mut crossed = [None; 8];
    crossed[Sheet::Spd] = Some(210.0);
    let mut max_frac = [None; 8];
    max_frac[Sheet::Spd] = Some(200.6);
    let mut min_frac = [None; 8];
    min_frac[Sheet::Spd] = Some(155.6);
    // Plafonds de score : CR au-delà de 40 ne rapporte plus (sans minimum, puis cap comme
    // `cap_crit` : minimum et plafond égaux), RES au-delà de 30.
    let mut cap_cr = [None; 8];
    cap_cr[Sheet::Cr] = Some(40.0);
    let mut cap_cr60 = [None; 8];
    cap_cr60[Sheet::Cr] = Some(60.0);
    let mut cap_res = [None; 8];
    cap_res[Sheet::Res] = Some(30.0);
    vec![
        BuildCriteria {
            weights: w,
            score_cap: cap_cr,
            ..Default::default()
        },
        BuildCriteria {
            sets: vec![vec![13, 15], vec![3, 15]],
            weights: w,
            min: min_cr,
            score_cap: cap_cr60,
            ..Default::default()
        },
        BuildCriteria {
            weights: stats::stats_from_names([("RES", 2.0), ("CD", 1.0), ("SPD", 1.0)]).unwrap(),
            score_cap: cap_res,
            ..Default::default()
        },
        BuildCriteria {
            weights: w,
            max: max_frac,
            spd_bonus_pct: 24.5,
            ..Default::default()
        },
        BuildCriteria {
            weights: stats::stats_from_names([("HP", 1.0), ("CD", 1.0)]).unwrap(),
            min: min_frac,
            spd_bonus_pct: 24.5,
            ..Default::default()
        },
        BuildCriteria {
            weights: w,
            ..Default::default()
        },
        BuildCriteria {
            sets: vec![vec![13, 15], vec![3, 15]],
            slot2: vec![Stat::Spd, Stat::AtkPct],
            weights: w,
            min: min_cr,
            ..Default::default()
        },
        BuildCriteria {
            sets: vec![vec![3]],
            weights: w,
            min: min_spd_hp,
            max: max_spd,
            spd_bonus_pct: 24.5, // vitesse fractionnaire avant arrondi
            ..Default::default()
        },
        BuildCriteria {
            sets: vec![vec![1, 4]],
            slot4: vec![Stat::Cd, Stat::Cr],
            weights: stats::stats_from_names([("HP", 1.0), ("CD", -0.5)]).unwrap(),
            min: min_cr,
            ..Default::default()
        },
        BuildCriteria {
            weights: w,
            min: min_spd_cd,
            max: max_spd,
            ..Default::default()
        },
        BuildCriteria {
            sets: vec![vec![1, 1, 1], vec![5]],
            weights: w,
            ..Default::default()
        },
        // Minimum au-dessus du maximum (speed tunes contradictoires) : Impossible, avec le max
        // atteignable sous le plafond.
        BuildCriteria {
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
            brute(&runes, &m, &c, true, Goal::Score, |_, sheet| {
                let s = search::objective(&m, &sheet, &c);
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
                        valid(&m, &build, &c, true, Goal::Score),
                        "seed {seed}: build invalide"
                    );
                    if search::intangible_set(&m, &build, &c).is_some() {
                        jokers += 1;
                    }
                }
                (SearchOutcome::Impossible { blocking }, None) => {
                    impossible += 1;
                    for (name, requested, max) in blocking {
                        let f = Sheet::from_name(name).unwrap();
                        assert_eq!(c.min[f], Some(requested));
                        let mut expected = f64::MIN;
                        brute(&runes, &m, &c, false, Goal::Stat(f), |_, sheet| {
                            expected = expected.max(value(&m, &sheet, &c, f));
                        });
                        assert!(
                            (max - expected).abs() < 1e-9,
                            "seed {seed} {name}: {max} vs {expected}"
                        );
                    }
                }
                (SearchOutcome::NoBuild { .. }, None) => {
                    let mut any = false;
                    brute(&runes, &m, &c, false, Goal::Score, |_, _| any = true);
                    assert!(!any, "seed {seed}: NoBuild although a build exists");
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
            brute(&runes, &m, &c, true, Goal::Score, |b, _| {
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
                let s = search::objective(&m, &search::sheet_with_intangible(&m, &build, &c), &c);
                assert!(s <= last + 1e-9, "seed {seed}: {s} after {last}");
                last = s;
                let mut sorted = ids.to_vec();
                sorted.sort();
                assert!(expected.contains(&sorted), "seed {seed}: build invalide");
                assert!(seen.insert(sorted), "seed {seed}: duplicate build");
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
    let mut c = BuildCriteria {
        sets: vec![vec![13, 15]],
        weights: stats::stats_from_names([("CD", 1.0)]).unwrap(),
        ..Default::default()
    };
    let SearchOutcome::Found { runes: ids, .. } = search::best_build(&m, &pool, &c) else {
        panic!("Violent/Will expected on this fixture");
    };
    let build: Vec<&Rune> = ids
        .iter()
        .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
        .collect();
    assert_eq!(
        stats::active_sets(&build, search::intangible_set(&m, &build, &c)),
        vec![13, 15]
    );

    let mut max_spd = f64::MIN;
    brute(&runes, &m, &c, false, Goal::Stat(Sheet::Spd), |_, sheet| {
        max_spd = max_spd.max(sheet[Sheet::Spd]);
    });
    c.min[Sheet::Spd] = Some(max_spd + 1.0);
    c.min[Sheet::Cd] = Some(0.0);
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
    let outcome = search::best_build(&m, &pool, &BuildCriteria::default());
    assert_eq!(
        outcome,
        SearchOutcome::NoBuild {
            reason: "no rune fits slot 2".into()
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
        eprintln!("no export in data/, test skipped");
        return;
    };
    let account = export::load(&path).unwrap();
    let pool: Vec<&Rune> = account.runes.iter().filter(|r| r.upgrade >= 12).collect();
    let m = account
        .monsters
        .iter()
        .find(|m| m.stars == 6 && m.level == 40)
        .unwrap();
    let mut c = BuildCriteria {
        sets: vec![vec![13, 15]],
        slot2: vec![Stat::Spd],
        weights: stats::stats_from_names([("SPD", 3.0), ("CR", 1.0), ("CD", 1.0), ("ATK", 1.0)])
            .unwrap(),
        ..Default::default()
    };
    c.min[Sheet::Cr] = Some(70.0);
    let start = std::time::Instant::now();
    let outcome = search::best_build(m, &pool, &c);
    let elapsed = start.elapsed();
    println!(
        "monster {} ({} runes): {outcome:?} in {elapsed:?}",
        m.master_id,
        pool.len()
    );
    if let SearchOutcome::Found { runes: ids, .. } = &outcome {
        let build: Vec<&Rune> = ids
            .iter()
            .map(|id| pool.iter().copied().find(|r| r.id == *id).unwrap())
            .collect();
        let sheet = search::sheet_with_intangible(m, &build, &c);
        println!(
            "fiche : SPD {:.0}, CR {:.0}, CD {:.0}, ATK {:.0}",
            sheet[Sheet::Spd],
            sheet[Sheet::Cr],
            sheet[Sheet::Cd],
            sheet[Sheet::Atk]
        );
    }
    assert!(elapsed.as_secs_f64() < 5.0, "trop lent : {elapsed:?}");

    // Pire cas indicatif : sets et main stats libres.
    let free = BuildCriteria {
        weights: c.weights,
        min: c.min,
        ..Default::default()
    };
    let start = std::time::Instant::now();
    let outcome = search::best_build(m, &pool, &free);
    println!("free sets: {outcome:?} in {:?}", start.elapsed());
}

/// Entre builds à égalité, la recherche rend toujours le premier dans l'ordre d'exploration :
/// slots dans l'ordre (ici tous de 4 runes), runes par objectif décroissant puis ordre du pool.
/// Le filtre de dominance et les threads n'y changent rien.
#[test]
fn ties_resolve_to_the_first_build_in_order() {
    let m = monster();
    let mut max_spd = [None; 8];
    max_spd[Sheet::Spd] = Some(150.0);
    let c = BuildCriteria {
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
        brute(&runes, &m, &c, true, Goal::Score, |build, sheet| {
            let s = search::objective(&m, &sheet, &c);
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
    assert!(tied > 10, "only {tied} tied cases");
}

/// La recherche contre l'énumération sur un critère : même objectif, un build du même objectif
/// (le même s'il est seul à ce niveau), et pour un `Impossible` le max de chaque minimum
/// bloquant. Rend l'issue : `Found`, `Impossible` ou `NoBuild`.
fn check_against_brute(
    runes: &[Rune],
    m: &Monster,
    c: &BuildCriteria,
    label: &str,
) -> &'static str {
    let pool: Vec<&Rune> = runes.iter().collect();
    let mut best: Option<(f64, Vec<Vec<u64>>)> = None;
    brute(runes, m, c, true, Goal::Score, |build, sheet| {
        let s = search::objective(m, &sheet, c);
        let mut ids: Vec<u64> = build.iter().map(|r| r.id).collect();
        ids.sort();
        match &mut best {
            Some((b, _)) if s < *b - 1e-9 => {}
            Some((b, tied)) if s <= *b + 1e-9 => tied.push(ids),
            _ => best = Some((s, vec![ids])),
        }
    });
    match (search::best_build(m, &pool, c), best) {
        (SearchOutcome::Found { runes: ids, score }, Some((expected, tied))) => {
            assert!(
                (score - expected).abs() < 1e-9,
                "{label}: {score} vs {expected}"
            );
            let mut sorted = ids.to_vec();
            sorted.sort();
            assert!(tied.contains(&sorted), "{label}: build outside the best");
            "Found"
        }
        (SearchOutcome::Impossible { blocking }, None) => {
            for (name, requested, max) in blocking {
                let (goal, asked) = match Derived::from_name(name) {
                    Some(d) => (Goal::Derived(d), c.derived.min[d as usize]),
                    None => {
                        let f = Sheet::from_name(name).unwrap();
                        (Goal::Stat(f), c.min[f])
                    }
                };
                assert_eq!(asked, Some(requested), "{label}");
                let mut expected = f64::MIN;
                brute(runes, m, c, false, goal, |_, sheet| {
                    let v = match goal {
                        Goal::Derived(d) => derived_values(m, &sheet, c)[d as usize],
                        Goal::Stat(f) => value(m, &sheet, c, f),
                        Goal::Score => unreachable!(),
                    };
                    expected = expected.max(v);
                });
                assert!(
                    (max - expected).abs() < 1e-6,
                    "{label} {name}: {max} vs {expected}"
                );
            }
            "Impossible"
        }
        (SearchOutcome::NoBuild { .. }, None) => {
            let mut any = false;
            brute(runes, m, c, false, Goal::Score, |_, _| any = true);
            assert!(!any, "{label}: NoBuild although a build exists");
            "NoBuild"
        }
        (got, expected) => panic!("{label}: {got:?} vs {expected:?}"),
    }
}

/// Poids et minimums sur `DMG` (Luna S3), `EHP` et `EHP_D`, contre la cible GB12, avec tours et
/// guilde.
#[test]
fn derived_stats_match_brute_force() {
    let m = monster();
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let luna = DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap();
    let make = |weights: [f64; 3], min: [Option<f64>; 3], linear: Stats| {
        let mut c = BuildCriteria {
            weights: linear,
            spd_bonus_pct: 24.5,
            ..Default::default()
        };
        let d = &mut c.derived;
        (d.weights, d.min) = (weights, min);
        d.combat_pct = [25.0; 3];
        d.cd_points = 25.0;
        d.skill = Some(luna.clone());
        (d.target_hp, d.target_def) = (238_620.0, 2208.0);
        c.derived.set_without(&m, c.spd_bonus_pct);
        c
    };
    let speed = stats::stats_from_names([("SPD", 3.0), ("CR", 1.0)]).unwrap();
    let none = [0.0; 8];
    let (mut found, mut impossible) = (0, 0);
    // L'énumération dérivée est lente sans optimisation : peu de tirages.
    for seed in 0..12 {
        let runes = fixture(seed);
        // EHP max atteignable, l'Intangible choisi sur l'EHP comme dans une relance.
        let probe = make([0.0; 3], [None; 3], none);
        let mut ehp_max = f64::MIN;
        brute(
            &runes,
            &m,
            &probe,
            false,
            Goal::Derived(Derived::Ehp),
            |_, sheet| ehp_max = ehp_max.max(derived_values(&m, &sheet, &probe)[1]),
        );
        let mut max_spd = make([0.0, 0.0, -1.0], [None; 3], speed);
        max_spd.max[Sheet::Spd] = Some(200.0);
        let mut mains = make([1.0, 0.0, 0.0], [None, Some(0.97 * ehp_max), None], none);
        mains.slot2 = vec![Stat::Spd, Stat::AtkPct];
        let cases = [
            ("EHP seul", make([0.0, 1.0, 0.0], [None; 3], none)),
            ("DMG seul", make([1.0, 0.0, 0.0], [None; 3], none)),
            (
                "min EHP",
                make([0.0; 3], [None, Some(0.97 * ehp_max), None], speed),
            ),
            ("negative EHP_D under max SPD", max_spd),
            ("DMG, min EHP, slot 2", mains),
        ];
        for (label, c) in cases {
            match check_against_brute(&runes, &m, &c, &format!("seed {seed} {label}")) {
                "Found" => found += 1,
                "Impossible" => impossible += 1,
                _ => {}
            }
        }
        // Inatteignable : `Impossible` sur l'EHP seul, avec le max de l'énumération.
        let c = make([0.0; 3], [None, Some(ehp_max + 1.0), None], speed);
        let label = format!("seed {seed} min EHP inatteignable");
        assert_eq!(check_against_brute(&runes, &m, &c, &label), "Impossible");
        impossible += 1;
        let pool: Vec<&Rune> = runes.iter().collect();
        if let SearchOutcome::Impossible { blocking } = search::best_build(&m, &pool, &c) {
            assert_eq!(blocking.len(), 1, "{label}");
            assert_eq!(blocking[0].0, "EHP", "{label}");
        }
    }
    assert!(found > 40 && impossible >= 12, "{found} {impossible}");
}
