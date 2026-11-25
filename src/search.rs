//! Recherche exacte du meilleur build d'un monstre : branch & bound, parallélisé avec rayon
//! sur les deux premiers slots explorés.
//!
//! Tout repose sur l'additivité de `stats` : chaque rune apporte des `Stats` fixes et un score
//! fixe, les bonus de set s'ajoutent sur les feuilles. Les bornes hautes ajoutent le meilleur
//! bonus de set encore possible, donc l'élagage reste exact.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use rayon::prelude::*;

use crate::export::{Monster, Rune, Stat};
use crate::stats::{self, Fiche, Stats};

pub type RuneId = u64;

#[derive(Debug, Clone, Default)]
pub struct Criteria {
    /// Combinaisons de sets acceptées, en ids (`stats::set_id`) : `[[13, 15]]` pour
    /// Violent + Will. Le build doit activer au moins ces sets. Vide = tout accepter.
    pub sets: Vec<Vec<u8>>,
    /// Main stats autorisées en slots 2, 4 et 6 (`Stat::from_name` lit les noms du TOML).
    /// Vide = toutes.
    pub slot2: Vec<Stat>,
    pub slot4: Vec<Stat>,
    pub slot6: Vec<Stat>,
    /// Sur les stats de fiche, indexés par `Fiche`. `Fiche::Spd` porte sur la vitesse de combat
    /// arrondie (`stats::ceil_speed`). `None` = pas de limite.
    pub min: [Option<f64>; 8],
    pub max: [Option<f64>; 8],
    pub weights: Stats,
    /// Bonus de vitesse en pourcent de la base : bonus du compte plus lead (15 + 24 = 39).
    pub spd_bonus_pct: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SearchOutcome {
    /// Runes rangées par slot (1 à 6) ; `score` = `stats::score` de la fiche.
    Found { runes: [RuneId; 6], score: f64 },
    /// (stat, demandé, max atteignable) pour chaque minimum inatteignable seul, max sur la même
    /// échelle que le minimum (vitesse de combat arrondie pour `SPD`). Si chaque minimum est atteignable
    /// seul mais pas tous ensemble, tous les minimums sont listés, avec max ≥ demandé.
    Impossible {
        blocking: Vec<(&'static str, f64, f64)>,
    },
    /// Aucun build ne respecte les sets, les main stats et les maximums, minimums mis à part.
    NoBuild { reason: String },
}

/// Tolérance des comparaisons de stats (sommes de f64 dans des ordres différents).
const EPS: f64 = 1e-9;
const NO_BUILD: &str = "aucun build ne respecte les sets, les main stats et les maximums";

pub fn best_build(m: &Monster, pool: &[&Rune], criteria: &Criteria) -> SearchOutcome {
    let base = stats::fiche_stats(m, &[]);
    let bonus = m.base[Fiche::Spd] * criteria.spd_bonus_pct / 100.0;
    // Les contraintes deviennent des écarts à la fiche sans runes.
    let shift = |i: usize| base[i] + if i == Fiche::Spd as usize { bonus } else { 0.0 };
    // La vitesse arrondie x' = ceil(x) : x' ≥ v ⇔ x > ⌈v⌉ − 1, x' ≤ v ⇔ x ≤ ⌊v⌋ (à EPS près,
    // `ceil_speed` comprise ; la recherche compare à EPS près elle aussi).
    let spd_lo = |v: f64| stats::ceil_speed(v) - 1.0 + 3.0 * EPS;
    let spd_hi = |v: f64| (v + EPS).floor();
    let bounds = |b: &[Option<f64>; 8], spd: &dyn Fn(f64) -> f64| -> Vec<(usize, f64)> {
        (0..8)
            .filter_map(|i| {
                b[i].map(|v| {
                    let v = if i == Fiche::Spd as usize { spd(v) } else { v };
                    (i, v - shift(i))
                })
            })
            .collect()
    };
    let (lo, hi) = (
        bounds(&criteria.min, &spd_lo),
        bounds(&criteria.max, &spd_hi),
    );
    let weights = criteria.weights;

    let score_of = |s: &Stats| stats::score_gain(m, s, &weights);
    let found =
        Problem::new(m, pool, criteria, &score_of, lo.clone(), hi.clone()).map(|p| p.solve());
    match found {
        Err(reason) => return SearchOutcome::NoBuild { reason },
        Ok(Some((_, idx))) => {
            let mut runes: Vec<&Rune> = idx.iter().map(|&i| pool[i]).collect();
            runes.sort_by_key(|r| r.slot);
            let score = stats::score(m, &stats::fiche_stats(m, &runes), &weights);
            return SearchOutcome::Found {
                runes: std::array::from_fn(|k| runes[k].id),
                score,
            };
        }
        Ok(None) if lo.is_empty() => {
            return SearchOutcome::NoBuild {
                reason: NO_BUILD.into(),
            };
        }
        Ok(None) => {}
    }

    // Une relance par minimum : ce minimum devient l'objectif, sans les autres minimums.
    let mut all = Vec::new();
    for (i, requested) in (0..8).filter_map(|i| criteria.min[i].map(|v| (i, v))) {
        let stat_of = |s: &Stats| s[i];
        let best = Problem::new(m, pool, criteria, &stat_of, vec![], hi.clone()).map(|p| p.solve());
        let Ok(Some((value, _))) = best else {
            return SearchOutcome::NoBuild {
                reason: NO_BUILD.into(),
            };
        };
        let max = shift(i) + value;
        let max = if i == Fiche::Spd as usize {
            stats::ceil_speed(max)
        } else {
            max
        };
        all.push((Fiche::ALL[i].name(), requested, max));
    }
    let blocking: Vec<_> = all.iter().copied().filter(|b| b.2 < b.1 - EPS).collect();
    SearchOutcome::Impossible {
        blocking: if blocking.is_empty() { all } else { blocking },
    }
}

struct Cand {
    value: f64,
    stats: Stats,
    set: u8,
    /// Index dans le pool.
    idx: usize,
}

struct Combo {
    /// (set, pièces demandées).
    need: Vec<(u8, u8)>,
    /// Borne haute des bonus de set d'un build qui respecte la combinaison : objectif, puis stats.
    ub_value: f64,
    ub: Stats,
}

struct Problem {
    /// Candidats par slot, dans l'ordre d'exploration, triés par objectif décroissant.
    slots: Vec<Vec<Cand>>,
    /// Somme des meilleurs (objectif, stats max, stats min) des slots à partir de k.
    suf_value: [f64; 7],
    suf_max: [Stats; 7],
    suf_min: [Stats; 7],
    /// avail[k][s] : nombre de slots à partir de k qui ont un candidat du set s.
    avail: [[u8; 256]; 7],
    combos: Vec<Combo>,
    pieces: [u8; 256],
    set_value: [f64; 256],
    set_stats: [Stats; 256],
    /// Contraintes (stat, écart) sur la somme runes + sets.
    lo: Vec<(usize, f64)>,
    hi: Vec<(usize, f64)>,
}

#[derive(Clone)]
struct State {
    counts: [u8; 256],
    partial: Stats,
    value: f64,
    sets: [u8; 6],
    chosen: [usize; 6],
    best: Option<(f64, [usize; 6])>,
}

/// f64 → u64 qui préserve l'ordre, scores négatifs compris (poids négatifs possibles).
fn key(f: f64) -> u64 {
    let b = f.to_bits();
    if b >> 63 == 1 { !b } else { b | 1 << 63 }
}

fn unkey(k: u64) -> f64 {
    f64::from_bits(if k >> 63 == 1 { k & !(1 << 63) } else { !k })
}

/// Meilleur apport de sets sur `r` runes libres : des 4 pièces et des 2 pièces, ou rien.
fn fill(r: usize, max4: f64, max2: f64) -> f64 {
    (0..=r / 4)
        .map(|a| a as f64 * max4 + ((r - 4 * a) / 2) as f64 * max2)
        .fold(0.0, f64::max)
}

impl Problem {
    fn new(
        m: &Monster,
        pool: &[&Rune],
        c: &Criteria,
        obj: &dyn Fn(&Stats) -> f64,
        lo: Vec<(usize, f64)>,
        hi: Vec<(usize, f64)>,
    ) -> Result<Self, String> {
        let mut pieces = [2u8; 256];
        for &(id, _, p) in stats::SETS {
            pieces[id as usize] = p as u8;
        }
        let set_stats: [Stats; 256] = std::array::from_fn(|s| stats::set_bonus(m, &[s as u8]));
        let set_value: [f64; 256] = std::array::from_fn(|s| obj(&set_stats[s]));

        let wanted: Vec<Vec<u8>> = if c.sets.is_empty() {
            vec![vec![]]
        } else {
            c.sets.clone()
        };
        // (need, pièces totales) des combinaisons qui tiennent en 6 runes.
        let mut needs: Vec<(Vec<(u8, u8)>, usize)> = Vec::new();
        for combo in &wanted {
            let mut need: Vec<(u8, u8)> = Vec::new();
            for &s in combo {
                match need.iter_mut().find(|n| n.0 == s) {
                    Some(n) => n.1 += pieces[s as usize],
                    None => need.push((s, pieces[s as usize])),
                }
            }
            let total: usize = need.iter().map(|n| n.1 as usize).sum();
            if total <= 6 {
                needs.push((need, total));
            }
        }
        if needs.is_empty() {
            return Err("aucune combinaison de sets ne tient en 6 runes".into());
        }
        // Si chaque combinaison occupe les 6 runes, seules leurs runes servent.
        let full = !c.sets.is_empty() && needs.iter().all(|n| n.1 == 6);
        let in_combos = |s: u8| needs.iter().any(|n| n.0.iter().any(|x| x.0 == s));

        let mut by_slot: Vec<Vec<Cand>> = (1..=6u8)
            .map(|slot| {
                let filter: &[Stat] = match slot {
                    2 => &c.slot2,
                    4 => &c.slot4,
                    6 => &c.slot6,
                    _ => &[],
                };
                let mut cands: Vec<Cand> = pool
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.slot == slot)
                    .filter(|(_, r)| filter.is_empty() || filter.contains(&r.main.stat))
                    .filter(|(_, r)| !full || in_combos(r.set_id))
                    .map(|(idx, r)| {
                        let stats = stats::rune_stats(m, r);
                        Cand {
                            value: obj(&stats),
                            stats,
                            set: r.set_id,
                            idx,
                        }
                    })
                    .collect();
                cands.sort_by(|a, b| b.value.total_cmp(&a.value));
                cands
            })
            .collect();
        if let Some(k) = by_slot.iter().position(|s| s.is_empty()) {
            return Err(format!("aucune rune ne convient en slot {}", k + 1));
        }
        // Les slots les plus étroits d'abord : moins de branches près de la racine.
        by_slot.sort_by_key(|s| s.len());

        let mut suf_value = [0.0; 7];
        let mut suf_max = [[0.0; 8]; 7];
        let mut suf_min = [[0.0; 8]; 7];
        let mut avail = [[0u8; 256]; 7];
        for k in (0..6).rev() {
            let cands = &by_slot[k];
            suf_value[k] = suf_value[k + 1] + cands[0].value;
            avail[k] = avail[k + 1];
            let mut seen = [false; 256];
            for cand in cands {
                if !std::mem::replace(&mut seen[cand.set as usize], true) {
                    avail[k][cand.set as usize] += 1;
                }
            }
            for i in 0..8 {
                let col = cands.iter().map(|c| c.stats[i]);
                suf_max[k][i] = suf_max[k + 1][i] + col.clone().fold(f64::MIN, f64::max);
                suf_min[k][i] = suf_min[k + 1][i] + col.fold(f64::MAX, f64::min);
            }
        }

        // Meilleur bonus d'un set 4 pièces / 2 pièces présent dans le pool, par dimension
        // (objectif, puis les 8 stats).
        let present: Vec<usize> = (0..256).filter(|&s| avail[0][s] > 0).collect();
        let dim = |s: usize, d: usize| {
            if d == 0 {
                set_value[s]
            } else {
                set_stats[s][d - 1]
            }
        };
        let best_of = |p: u8, d: usize| {
            present
                .iter()
                .filter(|&&s| pieces[s] == p)
                .map(|&s| dim(s, d))
                .fold(0.0, f64::max)
        };
        let combos = needs
            .into_iter()
            .map(|(need, total)| {
                let ub = |d: usize| {
                    need.iter()
                        .map(|&(s, n)| (n / pieces[s as usize]) as f64 * dim(s as usize, d))
                        .sum::<f64>()
                        + fill(6 - total, best_of(4, d), best_of(2, d))
                };
                Combo {
                    ub_value: ub(0),
                    ub: std::array::from_fn(|i| ub(i + 1)),
                    need,
                }
            })
            .collect();

        Ok(Problem {
            slots: by_slot,
            suf_value,
            suf_max,
            suf_min,
            avail,
            combos,
            pieces,
            set_value,
            set_stats,
            lo,
            hi,
        })
    }

    /// Meilleur build : (objectif runes + sets, indices dans le pool).
    fn solve(&self) -> Option<(f64, [usize; 6])> {
        let best = AtomicU64::new(key(f64::NEG_INFINITY));
        let start = State {
            counts: [0; 256],
            partial: [0.0; 8],
            value: 0.0,
            sets: [0; 6],
            chosen: [0; 6],
            best: None,
        };
        let (n0, n1) = (self.slots[0].len(), self.slots[1].len());
        (0..n0 * n1)
            .into_par_iter()
            .filter_map(|ab| {
                let mut st = start.clone();
                for (k, ci) in [(0, ab / n1), (1, ab % n1)] {
                    let (ub_value, ub) = self.set_bound(k, &st.counts)?;
                    let c = &self.slots[k][ci];
                    let rest = self.suf_value[k + 1] + ub_value;
                    if st.value + c.value + rest <= unkey(best.load(Relaxed))
                        || !self.stats_ok(k, &st.partial, c, &ub)
                    {
                        return None;
                    }
                    st.push(k, c);
                }
                self.dfs(2, &mut st, &best);
                st.best
            })
            .reduce_with(|a, b| if b.0 > a.0 { b } else { a })
    }

    fn dfs(&self, k: usize, st: &mut State, best: &AtomicU64) {
        if k == 6 {
            self.leaf(st, best);
            return;
        }
        let Some((ub_value, ub)) = self.set_bound(k, &st.counts) else {
            return;
        };
        let rest = self.suf_value[k + 1] + ub_value;
        for c in &self.slots[k] {
            // Candidats triés : aucun des suivants ne fera mieux.
            if st.value + c.value + rest <= unkey(best.load(Relaxed)) {
                break;
            }
            if !self.stats_ok(k, &st.partial, c, &ub) {
                continue;
            }
            let saved = (st.partial, st.value);
            st.push(k, c);
            self.dfs(k + 1, st, best);
            (st.partial, st.value) = saved;
            st.counts[c.set as usize] -= 1;
        }
    }

    /// Minimums encore atteignables et maximums pas encore dépassés une fois `c` posé en slot k.
    fn stats_ok(&self, k: usize, partial: &Stats, c: &Cand, set_ub: &Stats) -> bool {
        self.lo
            .iter()
            .all(|&(i, v)| partial[i] + c.stats[i] + self.suf_max[k + 1][i] + set_ub[i] >= v - EPS)
            && self
                .hi
                .iter()
                // Les bonus de set sont positifs : ils ne baissent jamais une stat.
                .all(|&(i, v)| partial[i] + c.stats[i] + self.suf_min[k + 1][i] <= v + EPS)
    }

    /// Borne haute des bonus de set sur les combinaisons encore réalisables depuis le slot k,
    /// ou `None` s'il n'en reste aucune.
    fn set_bound(&self, k: usize, counts: &[u8; 256]) -> Option<(f64, Stats)> {
        let mut out: Option<(f64, Stats)> = None;
        for combo in &self.combos {
            let mut missing = 0;
            let feasible = combo.need.iter().all(|&(s, n)| {
                let lack = n.saturating_sub(counts[s as usize]);
                missing += lack as usize;
                lack <= self.avail[k][s as usize]
            });
            if !feasible || missing > 6 - k {
                continue;
            }
            let o = out.get_or_insert((f64::MIN, [f64::MIN; 8]));
            o.0 = o.0.max(combo.ub_value);
            for i in 0..8 {
                o.1[i] = o.1[i].max(combo.ub[i]);
            }
        }
        out
    }

    fn leaf(&self, st: &mut State, best: &AtomicU64) {
        let ok = |s: u8, n: u8| st.counts[s as usize] >= n;
        if !self
            .combos
            .iter()
            .any(|c| c.need.iter().all(|&(s, n)| ok(s, n)))
        {
            return;
        }
        let (mut total, mut fiche) = (st.value, st.partial);
        for (k, &s) in st.sets.iter().enumerate() {
            if st.sets[..k].contains(&s) {
                continue;
            }
            let n = (st.counts[s as usize] / self.pieces[s as usize]) as f64;
            if n > 0.0 {
                total += n * self.set_value[s as usize];
                for (f, b) in fiche.iter_mut().zip(self.set_stats[s as usize]) {
                    *f += n * b;
                }
            }
        }
        if self.lo.iter().any(|&(i, v)| fiche[i] < v - EPS)
            || self.hi.iter().any(|&(i, v)| fiche[i] > v + EPS)
            || total <= unkey(best.load(Relaxed))
        {
            return;
        }
        st.best = Some((total, st.chosen));
        best.fetch_max(key(total), Relaxed);
    }
}

impl State {
    fn push(&mut self, k: usize, c: &Cand) {
        for i in 0..8 {
            self.partial[i] += c.stats[i];
        }
        self.value += c.value;
        self.counts[c.set as usize] += 1;
        self.sets[k] = c.set;
        self.chosen[k] = c.idx;
    }
}
