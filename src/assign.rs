//! Répartition des runes entre les monstres des critères.

use std::collections::{HashMap, HashSet};

use rayon::prelude::*;

use crate::config::{self, Config, Mode, SpeedTune};
use crate::export::{Account, Monster, Rune};
use crate::search::{self, Criteria, PROGRESS, RuneId, SearchOutcome, SearchStats};
use crate::stats::{self, Fiche};

#[derive(Debug, Clone)]
pub struct Assignment {
    pub unit_id: u64,
    pub name: String,
    pub outcome: SearchOutcome,
    /// Critères passés à `best_build`, speed tunes compris (`spd_bonus_pct` y est). Après
    /// `balance`, les bornes SPD des speed tunes sont celles du glouton (les tunes sont
    /// revérifiés sur les vitesses réelles, pas sur ces bornes).
    pub criteria: Criteria,
    /// Runes portées à la fin : le build si `Found`, sinon les runes actuelles encore libres.
    pub runes: Vec<RuneId>,
    pub trace: Trace,
}

/// Ce que `--debug` montre d'un monstre (vide hors recherche).
#[derive(Debug, Clone, Default)]
pub struct Trace {
    /// D'où viennent les bornes SPD : « min 172 (TOML) », « max 178 car Teshar >= Teon + 1 ».
    pub speed_bounds: Vec<String>,
    pub search: SearchStats,
}

/// Vitesse de combat : `ceil(SPD de fiche (runes projetées, sets, Intangible compris) + base ×
/// bonus / 100)`, où le bonus `c.spd_bonus_pct` est celui du compte plus le lead.
pub fn combat_speed(m: &Monster, runes: &[&Rune], c: &Criteria) -> f64 {
    stats::ceil_speed(
        search::fiche(m, runes, c)[Fiche::Spd] + m.base[Fiche::Spd] * c.spd_bonus_pct / 100.0,
    )
}

/// Runes `upgrade >= seuil`, hors runes des monstres exclus.
pub fn pool<'a>(account: &'a Account, config: &Config) -> Vec<&'a Rune> {
    account
        .runes
        .iter()
        .filter(|r| r.upgrade >= config.threshold)
        .filter(|r| !r.owner.is_some_and(|o| config.excluded.contains(&o)))
        .collect()
}

/// Mode glouton : par priorité croissante, chaque monstre prend son meilleur build parmi les
/// runes restantes. Résultat dans l'ordre de traitement.
pub fn greedy(account: &Account, config: &Config) -> Vec<Assignment> {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let mut pool = pool(account, config);
    let mut taken: Vec<RuneId> = Vec::new();
    // Vitesse de combat des monstres déjà traités.
    let mut speeds: HashMap<u64, f64> = HashMap::new();
    let mut order: Vec<_> = config.targets.iter().collect();
    order.sort_by_key(|t| t.priority);
    let name = |unit_id: u64| {
        config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == unit_id)
            .map_or("?", |t| t.name.as_str())
    };

    let n = order.len();
    let mut out = Vec::with_capacity(n);
    for (place, t) in order.into_iter().enumerate() {
        let m = &t.monster;
        PROGRESS.begin(format!("{} {}/{n}", t.name, place + 1));
        let mut criteria = t.criteria.clone();
        let mut speed_bounds: Vec<String> = [("min", &t.criteria.min), ("max", &t.criteria.max)]
            .into_iter()
            .filter_map(|(side, b)| b[Fiche::Spd].map(|v| format!("{side} {v} (TOML)")))
            .collect();
        // ponytail: une contrainte dont l'autre côté n'est pas encore runé est ignorée ici ;
        // le mode équilibré revérifie tout (`config.speed_tunes`).
        for st in &config.speed_tunes {
            let tune = || {
                let gap = if st.gap == 0.0 {
                    String::new()
                } else {
                    format!(" + {}", st.gap)
                };
                format!("{} >= {}{gap}", name(st.faster), name(st.slower))
            };
            if st.faster == m.unit_id
                && let Some(s) = speeds.get(&st.slower)
            {
                config::tighten_min(&mut criteria, s + st.gap);
                speed_bounds.push(format!("min {} car {}", s + st.gap, tune()));
            }
            if st.slower == m.unit_id
                && let Some(s) = speeds.get(&st.faster)
            {
                config::tighten_max(&mut criteria, s - st.gap);
                speed_bounds.push(format!("max {} car {}", s - st.gap, tune()));
            }
        }

        let (outcome, stats) = search::best_build_stats(m, &pool, &criteria);
        let runes: Vec<RuneId> = match &outcome {
            SearchOutcome::Found { runes, .. } => runes.to_vec(),
            // Il garde ses runes actuelles, sauf celles déjà prises par un plus prioritaire.
            _ => account
                .runes
                .iter()
                .filter(|r| r.owner == Some(m.unit_id) && !taken.contains(&r.id))
                .map(|r| r.id)
                .collect(),
        };
        pool.retain(|r| !runes.contains(&r.id));
        taken.extend(&runes);
        let worn: Vec<&Rune> = runes.iter().map(|id| by_id[id]).collect();
        speeds.insert(m.unit_id, combat_speed(m, &worn, &criteria));

        out.push(Assignment {
            unit_id: m.unit_id,
            name: t.name.clone(),
            outcome,
            criteria,
            runes,
            trace: Trace {
                speed_bounds,
                search: stats,
            },
        });
    }
    PROGRESS.begin("");
    out
}

/// Les runes en place des monstres des critères, sans recherche, par priorité croissante. Un
/// monstre sans ses 6 runes ressort en `NoBuild`.
pub fn current(account: &Account, config: &Config) -> Vec<Assignment> {
    let mut order: Vec<_> = config.targets.iter().collect();
    order.sort_by_key(|t| t.priority);
    order
        .into_iter()
        .map(|t| {
            let m = &t.monster;
            let mut worn: Vec<&Rune> = account
                .runes
                .iter()
                .filter(|r| r.owner == Some(m.unit_id))
                .collect();
            worn.sort_by_key(|r| r.slot);
            let outcome = match <[&Rune; 6]>::try_from(&worn[..]) {
                Ok(build) => SearchOutcome::Found {
                    runes: build.map(|r| r.id),
                    score: stats::score(
                        m,
                        &search::fiche(m, &worn, &t.criteria),
                        &t.criteria.weights,
                    ),
                },
                Err(_) => SearchOutcome::NoBuild {
                    reason: format!("{} runes en place sur 6", worn.len()),
                },
            };
            Assignment {
                unit_id: m.unit_id,
                name: t.name.clone(),
                outcome,
                criteria: t.criteria.clone(),
                runes: worn.iter().map(|r| r.id).collect(),
                trace: Trace::default(),
            }
        })
        .collect()
}

/// Répartition du mode de `config` : glouton, puis `balance` en mode équilibré.
pub fn run(account: &Account, config: &Config) -> Vec<Assignment> {
    let out = greedy(account, config);
    match config.mode {
        Mode::Glouton => out,
        Mode::Equilibre => balance(account, config, out),
    }
}

/// Tolérance des comparaisons de stats et d'objectif.
const EPS: f64 = 1e-9;

/// Mode équilibré, depuis le résultat de `greedy` (ordre de priorité). Maximise
/// Σ (N − rang + 1) × score relatif, où rang est la position (1 = le plus prioritaire) après tri
/// par `priorite`, et le score relatif le score divisé par celui de `best_build` sur le pool
/// complet, seul (`Target.criteria`). Mouvements : échanger les runes d'un slot entre deux
/// monstres, puis remplacer une rune par une rune libre du pool. Un mouvement n'est gardé que si
/// les builds touchés respectent leurs critères, que les speed tunes tiennent et que l'objectif
/// augmente strictement. Les monstres sans build (glouton ou seul) ne bougent pas.
// ponytail: recherche locale (premier mouvement améliorant, 100 passages max), pas d'optimum
// global ; un speed tune déjà cassé par le glouton n'est pas revérifié.
pub fn balance(account: &Account, config: &Config, mut out: Vec<Assignment>) -> Vec<Assignment> {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let full = pool(account, config);
    let target = |unit_id: u64| {
        config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == unit_id)
            .expect("assignation d'un monstre des critères")
    };
    let n = out.len();
    PROGRESS.begin("Mode équilibré");

    let solo: Vec<Option<f64>> = out
        .par_iter()
        .map(|a| {
            let t = target(a.unit_id);
            match (
                &a.outcome,
                search::best_build(&t.monster, &full, &t.criteria),
            ) {
                (SearchOutcome::Found { .. }, SearchOutcome::Found { score, .. })
                    if score > EPS =>
                {
                    Some(score)
                }
                _ => None,
            }
        })
        .collect();
    // (index dans `out`, poids (N − rang + 1) ÷ score seul, build par slot, score).
    let mut parts: Vec<(usize, f64, [RuneId; 6], f64)> = Vec::new();
    for (i, s) in solo.iter().enumerate() {
        let (Some(s), SearchOutcome::Found { runes, score }) = (s, &out[i].outcome) else {
            continue;
        };
        parts.push((i, (n - i) as f64 / s, *runes, *score));
    }

    let mut speeds: HashMap<u64, f64> = out
        .iter()
        .map(|a| {
            let worn: Vec<&Rune> = a.runes.iter().map(|id| by_id[id]).collect();
            let m = &target(a.unit_id).monster;
            (a.unit_id, combat_speed(m, &worn, &a.criteria))
        })
        .collect();
    let holds = |st: &SpeedTune, speeds: &HashMap<u64, f64>| {
        speeds[&st.faster] >= speeds[&st.slower] + st.gap - EPS
    };
    let tunes: Vec<&SpeedTune> = config
        .speed_tunes
        .iter()
        .filter(|st| holds(st, &speeds))
        .collect();
    let used: HashSet<RuneId> = out.iter().flat_map(|a| a.runes.iter().copied()).collect();
    let mut free: Vec<&Rune> = full.into_iter().filter(|r| !used.contains(&r.id)).collect();

    // Applique les nouveaux builds si tout tient et que l'objectif monte ; sinon ne touche rien.
    let mut try_move = |parts: &mut [(usize, f64, [RuneId; 6], f64)],
                        moves: &[(usize, [RuneId; 6])]| {
        let mut done = Vec::new();
        let mut gain = 0.0;
        for &(p, build) in moves {
            let (i, w, _, old) = parts[p];
            let t = target(out[i].unit_id);
            let Some((score, speed)) =
                evaluate(&t.monster, &t.criteria, &build.map(|id| by_id[&id]))
            else {
                return false;
            };
            gain += w * (score - old);
            done.push((p, build, score, speed));
        }
        let saved: Vec<(u64, f64)> = done
            .iter()
            .map(|d| {
                let u = out[parts[d.0].0].unit_id;
                (u, speeds.insert(u, d.3).unwrap_or_default())
            })
            .collect();
        if gain <= EPS || !tunes.iter().all(|st| holds(st, &speeds)) {
            speeds.extend(saved);
            return false;
        }
        for (p, build, score, _) in done {
            parts[p].2 = build;
            parts[p].3 = score;
        }
        true
    };

    for _ in 0..100 {
        let mut improved = false;
        for a in 0..parts.len() {
            for b in a + 1..parts.len() {
                for k in 0..6 {
                    let (mut ba, mut bb) = (parts[a].2, parts[b].2);
                    std::mem::swap(&mut ba[k], &mut bb[k]);
                    improved |= try_move(&mut parts, &[(a, ba), (b, bb)]);
                }
            }
        }
        for p in 0..parts.len() {
            for k in 0..6 {
                for f in free.iter_mut().filter(|r| r.slot as usize == k + 1) {
                    let mut build = parts[p].2;
                    let old = std::mem::replace(&mut build[k], f.id);
                    if try_move(&mut parts, &[(p, build)]) {
                        *f = by_id[&old];
                        improved = true;
                    }
                }
            }
        }
        if !improved {
            break;
        }
    }

    for (i, _, build, score) in parts {
        out[i].runes = build.to_vec();
        out[i].outcome = SearchOutcome::Found {
            runes: build,
            score,
        };
    }
    PROGRESS.begin("");
    out
}

/// Score et vitesse de combat d'un build, ou `None` s'il sort des critères : `best_build` sur
/// ses seules 6 runes, pour garder les règles au même endroit.
fn evaluate(m: &Monster, c: &search::Criteria, build: &[&Rune; 6]) -> Option<(f64, f64)> {
    match search::best_build(m, build, c) {
        SearchOutcome::Found { score, .. } => Some((score, combat_speed(m, build, c))),
        _ => None,
    }
}
