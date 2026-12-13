use swrayon::derived::{DamageSkill, DamageUse, Derived, Foe};
use swrayon::export::{self, Effect, Monster, Rune, Stat, Sub};
use swrayon::gear::{Artifact, Loadout, Relic, RelicFamily, RelicStat};
use swrayon::search::{self, BuildCriteria, DmgLinear, GearPool, SearchOutcome};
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
                ancient: false,
                locked: false,
                rarity: 5,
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

/// La stat d'une relance par minimum.
#[derive(Clone, Copy)]
enum Goal {
    Stat(Sheet),
    Derived(Derived),
}

/// Vitesse de combat et stats dérivées d'une fiche.
fn derived_values(m: &Monster, sheet: &Stats, c: &BuildCriteria) -> [f64; 3] {
    c.derived.values(m, sheet, value(m, sheet, c, Sheet::Spd))
}

/// Le build respecte-t-il les critères ? `with_min = false` ignore les minimums.
fn valid(m: &Monster, build: &[&Rune], c: &BuildCriteria, with_min: bool) -> bool {
    valid_with(m, build, &Loadout::default(), c, with_min)
}

/// `valid` avec un équipement : ses mains dans la fiche, ses effets dans les stats dérivées.
fn valid_with(
    m: &Monster,
    build: &[&Rune],
    loadout: &Loadout,
    c: &BuildCriteria,
    with_min: bool,
) -> bool {
    if build
        .iter()
        .filter(|r| r.set_id == stats::INTANGIBLE)
        .count()
        > 1
    {
        return false;
    }
    let joker = stats::intangible_set(build);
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
    let sheet = stats::sheet_with_gear(m, build, loadout);
    // `DMG` sans skill : minimum ignoré.
    let derived = derived_values(m, &sheet, &search::with_loadout(m, loadout, c));
    let derived_ok = Derived::ALL.into_iter().all(|d| {
        let i = d as usize;
        (d == Derived::Dmg && c.derived.uses.is_empty())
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
/// et sa fiche, Intangible compris.
fn brute(
    runes: &[Rune],
    m: &Monster,
    c: &BuildCriteria,
    with_min: bool,
    mut f: impl FnMut(&[&Rune], Stats),
) {
    let by_slot: Vec<Vec<&Rune>> = (1..=6)
        .map(|s| runes.iter().filter(|r| r.slot == s).collect())
        .collect();
    let mut idx = [0usize; 6];
    loop {
        let build: Vec<&Rune> = (0..6).map(|k| by_slot[k][idx[k]]).collect();
        if valid(m, &build, c, with_min) {
            f(&build, stats::sheet_with_intangible(m, &build));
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
            brute(&runes, &m, &c, true, |_, sheet| {
                let s = search::objective(&m, &sheet, &c);
                best = Some(best.map_or(s, |x: f64| x.max(s)));
            });
            match (
                search::best_build(&m, &pool, &GearPool::default(), &c),
                best,
            ) {
                (SearchOutcome::Found { build, score }, Some(expected)) => {
                    let ids = build.runes;
                    found += 1;
                    assert!(
                        (score - expected).abs() < 1e-9,
                        "seed {seed}: {score} vs {expected}"
                    );
                    let build: Vec<&Rune> = ids
                        .iter()
                        .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
                        .collect();
                    assert!(valid(&m, &build, &c, true), "seed {seed}: build invalide");
                    if stats::intangible_set(&build).is_some() {
                        jokers += 1;
                    }
                }
                (SearchOutcome::Impossible { blocking }, None) => {
                    impossible += 1;
                    for (name, requested, max) in blocking {
                        let f = Sheet::from_name(name).unwrap();
                        assert_eq!(c.min[f], Some(requested));
                        let mut expected = f64::MIN;
                        brute(&runes, &m, &c, false, |_, sheet| {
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
                    brute(&runes, &m, &c, false, |_, _| any = true);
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
            brute(&runes, &m, &c, true, |b, _| {
                let mut ids: Vec<u64> = b.iter().map(|r| r.id).collect();
                ids.sort();
                expected.insert(ids);
            });
            let mut last = f64::INFINITY;
            let mut seen = std::collections::HashSet::new();
            for b in search::Builds::new(&m, &pool, &GearPool::default(), &c) {
                let ids = b.runes;
                let build: Vec<&Rune> = ids
                    .iter()
                    .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
                    .collect();
                let s = search::objective(&m, &stats::sheet_with_intangible(&m, &build), &c);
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
    let SearchOutcome::Found { build, .. } =
        search::best_build(&m, &pool, &GearPool::default(), &c)
    else {
        panic!("Violent/Will expected on this fixture");
    };
    let ids = build.runes;
    let build: Vec<&Rune> = ids
        .iter()
        .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
        .collect();
    assert_eq!(
        stats::active_sets(&build, stats::intangible_set(&build)),
        vec![13, 15]
    );

    let mut max_spd = f64::MIN;
    brute(&runes, &m, &c, false, |_, sheet| {
        max_spd = max_spd.max(sheet[Sheet::Spd]);
    });
    c.min[Sheet::Spd] = Some(max_spd + 1.0);
    c.min[Sheet::Cd] = Some(0.0);
    assert_eq!(
        search::best_build(&m, &pool, &GearPool::default(), &c),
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
    let outcome = search::best_build(&m, &pool, &GearPool::default(), &BuildCriteria::default());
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
    let outcome = search::best_build(m, &pool, &GearPool::default(), &c);
    let elapsed = start.elapsed();
    println!(
        "monster {} ({} runes): {outcome:?} in {elapsed:?}",
        m.master_id,
        pool.len()
    );
    if let SearchOutcome::Found { build, .. } = &outcome {
        let build: Vec<&Rune> = build
            .runes
            .iter()
            .map(|id| pool.iter().copied().find(|r| r.id == *id).unwrap())
            .collect();
        let sheet = stats::sheet_with_intangible(m, &build);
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
    let outcome = search::best_build(m, &pool, &GearPool::default(), &free);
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
        brute(&runes, &m, &c, true, |build, sheet| {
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
            let SearchOutcome::Found { build, .. } =
                search::best_build(&m, &pool, &GearPool::default(), &c)
            else {
                panic!("seed {seed} : build attendu");
            };
            let ids = build.runes;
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
    brute(runes, m, c, true, |build, sheet| {
        let s = search::objective(m, &sheet, c);
        let mut ids: Vec<u64> = build.iter().map(|r| r.id).collect();
        ids.sort();
        match &mut best {
            Some((b, _)) if s < *b - 1e-9 => {}
            Some((b, tied)) if s <= *b + 1e-9 => tied.push(ids),
            _ => best = Some((s, vec![ids])),
        }
    });
    match (search::best_build(m, &pool, &GearPool::default(), c), best) {
        (SearchOutcome::Found { build, score }, Some((expected, tied))) => {
            let ids = build.runes;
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
                brute(runes, m, c, false, |_, sheet| {
                    let v = match goal {
                        Goal::Derived(d) => derived_values(m, &sheet, c)[d as usize],
                        Goal::Stat(f) => value(m, &sheet, c, f),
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
            brute(runes, m, c, false, |_, _| any = true);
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
        d.uses = vec![DamageUse {
            skill: luna.clone(),
            casts: 1,
            foes: vec![Foe {
                hp: 238_620.0,
                def: 2208.0,
                ..Foe::unknown()
            }],
        }];
        c.derived.set_without(&m, c.spd_bonus_pct);
        c
    };
    let speed = stats::stats_from_names([("SPD", 3.0), ("CR", 1.0)]).unwrap();
    let none = [0.0; 8];
    let (mut found, mut impossible) = (0, 0);
    // L'énumération dérivée est lente sans optimisation : peu de tirages.
    for seed in 0..12 {
        let runes = fixture(seed);
        // EHP max atteignable.
        let probe = make([0.0; 3], [None; 3], none);
        let mut ehp_max = f64::MIN;
        brute(&runes, &m, &probe, false, |_, sheet| {
            ehp_max = ehp_max.max(derived_values(&m, &sheet, &probe)[1])
        });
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
        if let SearchOutcome::Impossible { blocking } =
            search::best_build(&m, &pool, &GearPool::default(), &c)
        {
            assert_eq!(blocking.len(), 1, "{label}");
            assert_eq!(blocking[0].0, "EHP", "{label}");
        }
    }
    assert!(found > 40 && impossible >= 12, "{found} {impossible}");
}

fn artifact(id: u64, slot: u8, kind: u8, main: Stat, effects: Vec<(u16, f64)>) -> Artifact {
    let value = if main == Stat::Hp { 1500.0 } else { 100.0 };
    Artifact {
        id,
        slot,
        element: if slot == 1 { kind } else { 0 },
        archetype: if slot == 2 { kind } else { 0 },
        intangible: false,
        rank: 5,
        natural_rank: 5,
        level: 15,
        main: Some((main, value)),
        effects,
        owner: None,
    }
}

fn relic(id: u64, family: RelicFamily, stat: RelicStat, main: Stat, x: f64, b: f64) -> Relic {
    Relic {
        id,
        family,
        stat,
        upgrade: 15,
        main: Some((main, 10.0)),
        threshold: x,
        bonus: b,
        engraved: Vec::new(),
    }
}

/// Luna S3 contre une cible de feu (PV et DEF de GB12), tours et guilde, comme
/// `derived_stats_match_brute_force`.
fn dmg_criteria(weights: [f64; 3], min: [Option<f64>; 3], linear: Stats) -> BuildCriteria {
    let m = monster();
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let luna = DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap();
    let mut c = BuildCriteria {
        weights: linear,
        spd_bonus_pct: 24.5,
        ..Default::default()
    };
    let d = &mut c.derived;
    (d.weights, d.min) = (weights, min);
    d.combat_pct = [25.0; 3];
    d.cd_points = 25.0;
    d.uses = vec![DamageUse {
        skill: luna,
        casts: 1,
        foes: vec![Foe {
            hp: 238_620.0,
            def: 2208.0,
            element: "Fire".into(),
            ..Foe::unknown()
        }],
    }];
    c.derived.set_without(&m, c.spd_bonus_pct);
    c.gear.archetype = Some(1);
    c
}

/// Le meilleur build sur ces runes et cet équipement : (score, builds à égalité), par énumération
/// de chaque build et de chaque équipement qui va au monstre (« aucun » compris).
fn brute_gear(
    runes: &[Rune],
    m: &Monster,
    c: &BuildCriteria,
    gear: &GearPool,
    with_min: bool,
    mut f: impl FnMut(&[&Rune], &Loadout, Stats),
) {
    let fits = |a: &&&Artifact, slot: u8| {
        !a.intangible
            && m.stars == 6
            && a.slot == slot
            && if slot == 1 {
                a.element == m.element
            } else {
                c.gear.archetype == Some(a.archetype)
            }
    };
    let options = |slot: u8| -> Vec<Option<&Artifact>> {
        let mut v: Vec<Option<&Artifact>> = vec![None];
        v.extend(
            gear.artifacts
                .iter()
                .filter(|a| fits(a, slot))
                .map(|a| Some(*a)),
        );
        v
    };
    let (first, second) = (options(1), options(2));
    let mut relics: Vec<Option<&Relic>> = vec![None];
    relics.extend(gear.relics.iter().map(|r| Some(*r)));
    brute(
        runes,
        m,
        &BuildCriteria {
            min: [None; 8],
            max: [None; 8],
            ..c.clone()
        },
        false,
        |build, _| {
            for &a in &first {
                for &b in &second {
                    for &r in &relics {
                        let loadout = Loadout {
                            artifacts: [a, b],
                            relic: r,
                        };
                        if valid_with(m, build, &loadout, c, with_min) {
                            f(build, &loadout, stats::sheet_with_gear(m, build, &loadout));
                        }
                    }
                }
            }
        },
    );
}

/// (ids des runes triés, artefacts, relique) d'un build et de son équipement.
type Key = (Vec<u64>, [Option<u64>; 2], Option<u64>);

fn key_of(build: &[&Rune], loadout: &Loadout) -> Key {
    let mut ids: Vec<u64> = build.iter().map(|r| r.id).collect();
    ids.sort();
    let b = search::Build::with_loadout([0; 6], loadout);
    (ids, b.artifacts, b.relic)
}

/// La recherche contre l'énumération des runes et de l'équipement : même score, un build parmi
/// les meilleurs, et pour un `Impossible` le max de chaque minimum dérivé bloquant.
fn check_gear(
    runes: &[Rune],
    m: &Monster,
    c: &BuildCriteria,
    gear: &GearPool,
    label: &str,
) -> bool {
    let pool: Vec<&Rune> = runes.iter().collect();
    let mut best: Option<(f64, Vec<Key>)> = None;
    brute_gear(runes, m, c, gear, true, |build, loadout, _| {
        let s = search::build_score(m, build, loadout, c);
        let k = key_of(build, loadout);
        match &mut best {
            Some((b, _)) if s < *b - 1e-7 => {}
            Some((b, tied)) if s <= *b + 1e-7 => tied.push(k),
            _ => best = Some((s, vec![k])),
        }
    });
    match (search::best_build(m, &pool, gear, c), best) {
        (SearchOutcome::Found { build, score }, Some((expected, tied))) => {
            assert!(
                (score - expected).abs() < 1e-7,
                "{label}: {score} vs {expected}"
            );
            let worn: Vec<&Rune> = build
                .runes
                .iter()
                .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
                .collect();
            let k = key_of(&worn, &gear.loadout(&build));
            assert!(tied.contains(&k), "{label}: build outside the best: {k:?}");
            true
        }
        (SearchOutcome::Impossible { blocking }, None) => {
            for (name, _, max) in blocking {
                let Some(d) = Derived::from_name(name) else {
                    continue;
                };
                let mut expected = f64::MIN;
                brute_gear(runes, m, c, gear, false, |_, loadout, sheet| {
                    let v = derived_values(m, &sheet, &search::with_loadout(m, loadout, c));
                    expected = expected.max(v[d as usize]);
                });
                assert!(
                    (max - expected).abs() < 1e-6,
                    "{label} {name}: {max} vs {expected}"
                );
            }
            false
        }
        (SearchOutcome::NoBuild { .. }, None) => false,
        (got, expected) => panic!("{label}: {got:?} vs {expected:?}"),
    }
}

/// Le DMG max d'un pool de runes sans équipement.
fn max_dmg(runes: &[Rune], m: &Monster, c: &BuildCriteria) -> f64 {
    let mut max = f64::MIN;
    brute(runes, m, c, false, |_, sheet| {
        max = max.max(derived_values(m, &sheet, c)[0])
    });
    max
}

/// Un minimum `DMG` hors de portée des runes seules passe avec l'artefact qui frappe plus fort
/// la cible de feu ; un 5★ n'a pas d'artefact, donc pas de build.
#[test]
fn artifact_unlocks_a_dmg_minimum_and_a_five_star_has_none() {
    let mut m = monster();
    let runes = fixture(5);
    let pool: Vec<&Rune> = runes.iter().collect();
    let probe = dmg_criteria([0.0; 3], [None; 3], [0.0; 8]);
    let goal = 1.1 * max_dmg(&runes, &m, &probe);
    let speed = stats::stats_from_names([("SPD", 1.0)]).unwrap();
    let c = dmg_criteria([0.0; 3], [Some(goal), None, None], speed);
    let fire = artifact(7, 1, 1, Stat::Def, vec![(300, 25.0)]);
    let water = artifact(8, 1, 1, Stat::Atk, vec![(301, 25.0)]);
    let artifacts = [&fire, &water];
    let gear = GearPool {
        artifacts: &artifacts,
        relics: &[],
    };
    assert!(matches!(
        search::best_build(&m, &pool, &GearPool::default(), &c),
        SearchOutcome::Impossible { .. }
    ));
    let SearchOutcome::Found { build, .. } = search::best_build(&m, &pool, &gear, &c) else {
        panic!("the Fire artifact reaches DMG {goal}");
    };
    assert_eq!(build.artifacts, [Some(7), None]);
    let worn: Vec<&Rune> = build
        .runes
        .iter()
        .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
        .collect();
    let loadout = gear.loadout(&build);
    let sheet = stats::sheet_with_gear(&m, &worn, &loadout);
    let dmg = derived_values(&m, &sheet, &search::with_loadout(&m, &loadout, &c))[0];
    assert!(dmg >= goal - 1e-6, "{dmg} < {goal}");

    m.stars = 5;
    assert!(matches!(
        search::best_build(&m, &pool, &gear, &c),
        SearchOutcome::Impossible { .. }
    ));
    let weighted = dmg_criteria([1.0, 0.0, 0.0], [None; 3], speed);
    let SearchOutcome::Found { build, .. } = search::best_build(&m, &pool, &gear, &weighted) else {
        panic!("a 5★ still has a build");
    };
    assert_eq!(build.artifacts, [None, None]);
}

/// Un intangible, si fort soit-il, n'est jamais pris : l'artefact normal l'est.
#[test]
fn intangible_artifact_is_never_chosen() {
    let m = monster();
    let runes = fixture(2);
    let pool: Vec<&Rune> = runes.iter().collect();
    let c = dmg_criteria([1.0, 0.0, 0.0], [None; 3], [0.0; 8]);
    let mut element = artifact(1, 1, 1, Stat::Atk, vec![(402, 30.0), (300, 25.0)]);
    element.intangible = true;
    let mut style = artifact(2, 2, 98, Stat::Atk, vec![(402, 30.0), (300, 25.0)]);
    style.intangible = true;
    let normal = artifact(3, 1, 1, Stat::Atk, vec![(402, 6.0)]);
    let archetype = artifact(4, 2, 1, Stat::Atk, vec![(300, 5.0)]);
    let artifacts = [&element, &style, &normal, &archetype];
    let gear = GearPool {
        artifacts: &artifacts,
        relics: &[],
    };
    let SearchOutcome::Found { build, .. } = search::best_build(&m, &pool, &gear, &c) else {
        panic!("build expected");
    };
    assert_eq!(build.artifacts, [Some(3), Some(4)]);
}

/// La relique Valiant (+2 % d'ATK par tranche de 100 de vitesse) bat une relique sans
/// propriété à la main plus forte : le bonus exact de la feuille compte.
#[test]
fn best_relic_is_chosen() {
    let m = monster();
    let runes = fixture(9);
    let pool: Vec<&Rune> = runes.iter().collect();
    let c = BuildCriteria {
        weights: stats::stats_from_names([("ATK", 1.0)]).unwrap(),
        spd_bonus_pct: 24.5,
        ..Default::default()
    };
    let valiant = relic(
        1,
        RelicFamily::Valiant,
        RelicStat::Spd,
        Stat::AtkPct,
        100.0,
        2.0,
    );
    let mut plain = relic(
        2,
        RelicFamily::Valiant,
        RelicStat::Spd,
        Stat::AtkPct,
        0.0,
        0.0,
    );
    plain.main = Some((Stat::AtkPct, 11.0));
    let hp = relic(
        3,
        RelicFamily::Primal,
        RelicStat::Atk,
        Stat::HpPct,
        500.0,
        2.0,
    );
    let relics = [&plain, &hp, &valiant];
    let gear = GearPool {
        artifacts: &[],
        relics: &relics,
    };
    let SearchOutcome::Found { build, score } = search::best_build(&m, &pool, &gear, &c) else {
        panic!("build expected");
    };
    assert_eq!(build.relic, Some(1));
    assert!(check_gear(&runes, &m, &c, &gear, "relic"));
    let worn: Vec<&Rune> = build
        .runes
        .iter()
        .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
        .collect();
    let plain_score = search::build_score(
        &m,
        &worn,
        &Loadout {
            artifacts: [None, None],
            relic: Some(&plain),
        },
        &c,
    );
    assert!(score > plain_score + 1e-9, "{score} vs {plain_score}");
}

/// 8 artefacts tirés au hasard (dont 2 ni de l'élément ni de l'archétype du monstre) et
/// 4 reliques.
fn gear_fixture() -> (Vec<Artifact>, Vec<Relic>) {
    use RelicFamily::{Conquest, Primal, Valiant};
    let mut rng = Lcg(77);
    let effects = [
        (402, 6.0),
        (219, 4.0),
        (224, 4.0),
        (300, 5.0),
        (215, 8.0),
        (222, 6.0),
        (218, 0.3),
    ];
    let mains = [Stat::Hp, Stat::Atk, Stat::Def];
    let mut artifacts = Vec::new();
    for id in 0..8u64 {
        let slot = 1 + (id % 2) as u8;
        // Un sur quatre n'est ni de l'élément ni de l'archétype du monstre.
        let kind = if id % 4 == 3 { 2 } else { 1 };
        let picked: Vec<(u16, f64)> = (0..2)
            .map(|_| {
                let (e, roll) = effects[rng.next(effects.len())];
                (e, roll * (1 + rng.next(3)) as f64)
            })
            .collect();
        artifacts.push(artifact(100 + id, slot, kind, mains[rng.next(3)], picked));
    }
    let relics = vec![
        relic(1, Valiant, RelicStat::Spd, Stat::AtkPct, 100.0, 2.0),
        relic(2, Conquest, RelicStat::Atk, Stat::HpPct, 500.0, 1.0),
        relic(3, Primal, RelicStat::Def, Stat::DefPct, 250.0, 2.0),
        relic(4, Valiant, RelicStat::Spd, Stat::HpPct, 150.0, 2.0),
    ];
    (artifacts, relics)
}

/// Le filtre de dominance de l'équipement garde l'optimum : même score qu'une énumération de
/// chaque build et de chaque équipement, avec `DMG` exact (poids, minimum), `DMG` linéarisé,
/// poids écrits, `EHP` et un poids négatif.
#[test]
fn gear_dominance_keeps_the_optimum() {
    let m = monster();
    let (artifacts, relics) = gear_fixture();
    let arts: Vec<&Artifact> = artifacts.iter().collect();
    let rels: Vec<&Relic> = relics.iter().collect();
    let gear = GearPool {
        artifacts: &arts,
        relics: &rels,
    };
    let speed = stats::stats_from_names([("SPD", 2.0), ("ATK", 1.0)]).unwrap();
    let none = [0.0; 8];
    let mut found = 0;
    for seed in 0..3 {
        let runes = fixture(seed);
        let probe = dmg_criteria([0.0; 3], [None; 3], none);
        let dmg = max_dmg(&runes, &m, &probe);
        let mut named = dmg_criteria([1.0, 0.0, 0.0], [None; 3], none);
        named.gear.named = vec![(215, 1.0 / 8.0)];
        let mut linear = dmg_criteria([0.0; 3], [None; 3], speed);
        let sheet = stats::sheet_stats(&m, &[], None);
        linear.gear.dmg = Some(DmgLinear {
            sheet,
            speed: stats::combat_speed(&m, &sheet, linear.spd_bonus_pct),
            mods: Default::default(),
            without: Default::default(),
            relic: None,
            scale: 2.0,
        });
        let mut negative = dmg_criteria([0.0, 0.0, -1.0], [None; 3], speed);
        negative.max[Sheet::Spd] = Some(200.0);
        let cases = [
            ("DMG and Life Drain", named),
            (
                "min DMG",
                dmg_criteria([0.0; 3], [Some(1.05 * dmg), None, None], speed),
            ),
            ("linear DMG", linear),
            ("EHP", dmg_criteria([0.0, 1.0, 0.0], [None; 3], speed)),
            ("negative EHP_D", negative),
        ];
        for (label, c) in cases {
            if check_gear(&runes, &m, &c, &gear, &format!("seed {seed} {label}")) {
                found += 1;
            }
        }
    }
    assert!(found >= 12, "{found}");
}

/// Avec de l'équipement, `Builds` rend chaque jeu de runes valide une fois, avec son meilleur
/// équipement, par score décroissant.
#[test]
fn builds_give_each_rune_set_its_best_gear() {
    let m = monster();
    let (artifacts, relics) = gear_fixture();
    let arts: Vec<&Artifact> = artifacts.iter().collect();
    let rels: Vec<&Relic> = relics.iter().collect();
    let gear = GearPool {
        artifacts: &arts,
        relics: &rels,
    };
    let speed = stats::stats_from_names([("SPD", 2.0), ("ATK", 1.0)]).unwrap();
    let mut total = 0;
    for seed in 0..2 {
        let runes = fixture(seed);
        let pool: Vec<&Rune> = runes.iter().collect();
        let mut named = dmg_criteria([1.0, 0.0, 0.0], [None; 3], [0.0; 8]);
        named.gear.named = vec![(215, 1.0 / 8.0)];
        named.sets = vec![vec![13], vec![15, 4]];
        let mut ehp = dmg_criteria([0.0, 1.0, 0.0], [None; 3], speed);
        ehp.max[Sheet::Spd] = Some(190.0);
        for c in [named, ehp] {
            let mut best: std::collections::HashMap<Vec<u64>, f64> = Default::default();
            brute_gear(&runes, &m, &c, &gear, true, |build, loadout, _| {
                let s = search::build_score(&m, build, loadout, &c);
                let e = best.entry(key_of(build, loadout).0).or_insert(f64::MIN);
                *e = e.max(s);
            });
            let mut last = f64::INFINITY;
            let mut seen = std::collections::HashSet::new();
            for b in search::Builds::new(&m, &pool, &gear, &c) {
                let worn: Vec<&Rune> = b
                    .runes
                    .iter()
                    .map(|id| runes.iter().find(|r| r.id == *id).unwrap())
                    .collect();
                let s = search::build_score(&m, &worn, &gear.loadout(&b), &c);
                assert!(s <= last + 1e-9, "seed {seed}: {s} after {last}");
                last = s;
                let mut ids = b.runes.to_vec();
                ids.sort();
                let expected = best.get(&ids).copied();
                assert!(
                    expected.is_some_and(|e| (e - s).abs() < 1e-7),
                    "seed {seed}: {s} vs {expected:?}"
                );
                assert!(seen.insert(ids), "seed {seed}: duplicate rune set");
            }
            assert_eq!(seen.len(), best.len(), "seed {seed}");
            total += seen.len();
        }
    }
    assert!(total > 100, "{total}");
}
