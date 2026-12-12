//! Recherche exacte du meilleur build d'un monstre : branch & bound, parallélisé avec rayon
//! sur les premiers slots explorés (jusqu'à trois).
//!
//! Tout repose sur l'additivité de `stats` : chaque rune apporte des `Stats` fixes et un score
//! fixe, les bonus de set s'ajoutent sur les feuilles. Les bornes hautes ajoutent le meilleur
//! bonus de set encore possible, donc l'élagage reste exact. Une rune Intangible (au plus une
//! par build) complète le seul set cassé du build, comme en jeu (`stats::intangible_set`).
//!
//! Avant chaque recherche, un filtre de dominance retire, dans un même slot et un même set
//! (Intangible à part), toute rune qu'une rune placée avant elle vaut au moins sur l'objectif,
//! sur chaque stat qui a un minimum et, à l'envers, sur chaque stat qui a un plafond : un build
//! qui utilise la première marche aussi bien avec la seconde.
//!
//! Les stats dérivées (`DMG`, `EHP`, `EHP_D`, voir `derived`) ne sont pas additives : leur terme
//! s'ajoute à l'objectif sur la fiche absolue de la feuille, et les bornes le calculent sur le
//! max atteignable de chaque stat, plafonné. Elles croissent avec chaque stat qu'elles utilisent,
//! donc la borne reste exacte ; ces stats entrent dans le filtre de dominance comme si elles
//! avaient un minimum. Sans critère dérivé, rien de tout cela ne tourne.

use std::collections::{BinaryHeap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::derived::{DamageUse, Derived, DerivedCriteria};
use crate::export::{Monster, Rune, Stat};
use crate::skills::Var;
use crate::stats::{self, INTANGIBLE, Sheet, Stats};

pub type RuneId = u64;

#[derive(Debug, Clone, Default)]
pub struct BuildCriteria {
    /// Combinaisons de sets acceptées, en ids (`stats::set_id`) : `[[13, 15]]` pour
    /// Violent + Will. Le build doit activer au moins ces sets. Vide = tout accepter.
    pub sets: Vec<Vec<u8>>,
    /// Main stats autorisées en slots 2, 4 et 6 (`Stat::from_name` lit les noms du TOML).
    /// Vide = toutes.
    pub slot2: Vec<Stat>,
    pub slot4: Vec<Stat>,
    pub slot6: Vec<Stat>,
    /// Sur les stats de fiche, indexés par `Sheet`. `Sheet::Spd` porte sur la vitesse de combat
    /// arrondie (`stats::ceil_speed`). `None` = pas de limite.
    pub min: [Option<f64>; 8],
    pub max: [Option<f64>; 8],
    pub weights: Stats,
    /// Plafond de score par stat de fiche (CR, ACC, RES) : au-delà, un poids positif ne
    /// rapporte plus rien. Ce n'est pas un maximum : le build reste permis. `None` = sans plafond.
    pub score_cap: [Option<f64>; 8],
    /// Bonus de vitesse en pourcent de la base : bonus du compte plus lead (15 + 24 = 39).
    pub spd_bonus_pct: f64,
    /// `DMG`, `EHP` et `EHP_D` : vide par défaut.
    pub derived: DerivedCriteria,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SearchOutcome {
    /// Runes rangées par slot (1 à 6) ; `score` = `objective` de la fiche.
    Found { runes: [RuneId; 6], score: f64 },
    /// (stat, demandé, max atteignable) pour chaque minimum inatteignable seul, max sur la même
    /// échelle que le minimum (vitesse de combat arrondie pour `SPD`). Si chaque minimum est atteignable
    /// seul mais pas tous ensemble, tous les minimums sont listés, avec max ≥ demandé. Les stats de
    /// fiche d'abord, puis les stats dérivées (`Derived::name`).
    Impossible {
        blocking: Vec<(&'static str, f64, f64)>,
    },
    /// Aucun build ne respecte les sets, les main stats et les maximums, minimums mis à part.
    NoBuild { reason: String },
}

/// Compteurs d'une recherche, pour `--debug`. Recherche principale et relances additionnées.
#[derive(Debug, Clone, Default)]
pub struct SearchStats {
    /// (avant, après) le filtre de dominance, par slot 1 à 6, de la recherche principale ; vide
    /// si elle n'a pas pu se poser.
    pub candidates: Vec<(usize, usize)>,
    /// Branches de tête de la recherche principale : le travail partagé entre les threads.
    pub branches: usize,
    /// Runes posées, et candidats écartés par une borne ou une contrainte.
    pub nodes: u64,
    pub pruned: u64,
    pub elapsed: Duration,
    /// (stat, max atteignable) de chaque relance d'un `Impossible`, dans l'ordre des stats.
    pub relaunches: Vec<(&'static str, f64)>,
}

impl SearchStats {
    /// Cumule une autre recherche : compteurs et temps additionnés, le reste remplacé s'il est
    /// renseigné.
    pub fn add(&mut self, other: SearchStats) {
        self.nodes += other.nodes;
        self.pruned += other.pruned;
        self.elapsed += other.elapsed;
        if !other.candidates.is_empty() {
            self.candidates = other.candidates;
            self.branches = other.branches;
        }
        if !other.relaunches.is_empty() {
            self.relaunches = other.relaunches;
        }
    }
}

/// Avancement du calcul en cours, lu par l'affichage de la progression.
// ponytail: un seul état global ; deux calculs en même temps s'y mélangent, un état par
// calcul si la GUI en lance plusieurs.
pub struct Progress {
    /// « Teshar 2/5 » ; vide = rien à afficher.
    label: Mutex<String>,
    done: AtomicU64,
    total: AtomicU64,
    /// `key` du meilleur score de la recherche principale, 0 = aucun.
    best: AtomicU64,
}

pub static PROGRESS: Progress = Progress {
    label: Mutex::new(String::new()),
    done: AtomicU64::new(0),
    total: AtomicU64::new(0),
    best: AtomicU64::new(0),
};

impl Progress {
    /// Nouvelle étape (un monstre) : compteurs remis à zéro. Un libellé vide masque la ligne.
    pub fn begin(&self, label: impl Into<String>) {
        if let Ok(mut l) = self.label.lock() {
            *l = label.into();
        }
        self.done.store(0, Relaxed);
        self.total.store(0, Relaxed);
        self.best.store(0, Relaxed);
    }

    /// Part faite de l'étape en cours, entre 0 et 1 ; `None` tant qu'elle n'est pas connue.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Relaxed);
        (total > 0).then(|| (self.done.load(Relaxed) as f32 / total as f32).min(1.0))
    }

    /// « Teshar 2/5 · 43 % · 12 s · meilleur 85.3 », ou `None` hors calcul.
    pub fn line(&self, elapsed: Duration) -> Option<String> {
        let label = self.label.lock().ok()?.clone();
        if label.is_empty() {
            return None;
        }
        let (done, total) = (self.done.load(Relaxed), self.total.load(Relaxed));
        let pct = (done * 100).checked_div(total).unwrap_or(0);
        let best = match self.best.load(Relaxed) {
            0 => "no build".to_string(),
            k => format!("best {:.1}", unkey(k)),
        };
        Some(format!(
            "{label} · {pct} % · {} s · {best}",
            elapsed.as_secs()
        ))
    }
}

/// Tolérance des comparaisons de stats (sommes de f64 dans des ordres différents).
const EPS: f64 = 1e-9;
const NO_BUILD: &str = "no build meets the sets, the main stats and the maximums";
const J: usize = INTANGIBLE as usize;

/// Ce que les plafonds de score retirent à une fiche : poids positif × dépassement, en rolls.
fn over_cap(m: &Monster, sheet: &Stats, c: &BuildCriteria) -> f64 {
    let excess: Stats =
        std::array::from_fn(|i| c.score_cap[i].map_or(0.0, |cap| (sheet[i] - cap).max(0.0)));
    stats::score_gain(m, &excess, &c.weights.map(|w| w.max(0.0)))
}

/// L'objectif d'une fiche : `stats::score` sur les poids moins ce qui dépasse les plafonds de
/// score, plus `DerivedCriteria::score` sur les stats dérivées à la vitesse de combat de la fiche.
pub fn objective(m: &Monster, sheet: &Stats, c: &BuildCriteria) -> f64 {
    let linear = stats::score(m, sheet, &c.weights) - over_cap(m, sheet, c);
    if c.derived.is_empty() {
        linear
    } else {
        linear + derived_score(m, sheet, c)
    }
}

fn derived_score(m: &Monster, sheet: &Stats, c: &BuildCriteria) -> f64 {
    let speed = stats::combat_speed(m, sheet, c.spd_bonus_pct);
    c.derived.score(&c.derived.values(m, sheet, speed))
}

/// La fiche sans runes : base, plus les mains de l'équipement du monstre (`DerivedCriteria::gear`).
fn bare_sheet(m: &Monster, c: &BuildCriteria) -> Stats {
    c.derived.gear.apply(stats::sheet_stats(m, &[], None))
}

/// La fiche d'un build avec l'équipement du monstre : celle que `objective` attend.
pub fn with_gear(m: &Monster, runes: &[&Rune], c: &BuildCriteria) -> Stats {
    c.derived.gear.apply(stats::sheet_with_intangible(m, runes))
}

pub fn best_build(m: &Monster, pool: &[&Rune], criteria: &BuildCriteria) -> SearchOutcome {
    best_build_stats(m, pool, criteria).0
}

/// `best_build`, avec ses compteurs.
pub fn best_build_stats(
    m: &Monster,
    pool: &[&Rune],
    criteria: &BuildCriteria,
) -> (SearchOutcome, SearchStats) {
    let clock = Instant::now();
    let mut info = SearchStats::default();
    let outcome = find_best(m, pool, criteria, &mut info);
    info.elapsed = clock.elapsed();
    (outcome, info)
}

/// Un build qui respecte les critères, le premier trouvé, ou `None` s'il n'y en a aucun : une
/// recherche « existe-t-il », avec le filtre de dominance, qui s'arrête au premier build. Lequel
/// sort dépend des threads ; son existence, non. Compteurs sans les candidats par slot.
pub fn any_build(
    m: &Monster,
    pool: &[&Rune],
    criteria: &BuildCriteria,
) -> (Option<[RuneId; 6]>, SearchStats) {
    let clock = Instant::now();
    let mut info = SearchStats::default();
    let Limits {
        lo,
        hi,
        shift,
        crossed,
    } = limits(m, criteria);
    let score_of = |s: &Stats| stats::score_gain(m, s, &criteria.weights);
    let derived = DerivedTerm::new(m, criteria, &shift);
    let found = Problem::new(
        m,
        pool,
        criteria,
        &score_of,
        lo,
        hi,
        true,
        derived,
        &criteria.score_cap,
    )
    .ok()
    .filter(|_| !crossed)
    // `stop` sous tout objectif : le premier build arrête la recherche.
    .and_then(|p| p.solve(f64::MIN, None, &mut info));
    info.elapsed = clock.elapsed();
    let build = found.map(|(_, idx)| {
        let mut runes = idx.map(|i| pool[i]);
        runes.sort_by_key(|r| r.slot);
        runes.map(|r| r.id)
    });
    (build, info)
}

/// Les builds d'un monstre qui respectent ses critères, du meilleur score au moins bon (à score
/// égal, dans l'ordre d'exploration), sans filtre de dominance : une rune dominée pour ce
/// monstre peut laisser la meilleure à un autre. Runes rangées par slot. Ils arrivent par
/// paquets, de taille doublée à chaque fois : chaque paquet est une recherche qui repasse par
/// tous les builds déjà rendus.
pub struct Builds {
    problem: Option<Problem>,
    /// (slot, id) de chaque rune du pool.
    runes: Vec<(u8, RuneId)>,
    /// Score de la fiche nue, pour la progression.
    offset: f64,
    queue: VecDeque<Hit>,
    after: Option<Hit>,
    cap: usize,
    exhausted: bool,
    /// Nœuds et élagages de tous les paquets, temps compris.
    pub stats: SearchStats,
}

impl Builds {
    pub fn new(m: &Monster, pool: &[&Rune], criteria: &BuildCriteria) -> Builds {
        let Limits {
            lo,
            hi,
            shift,
            crossed,
        } = limits(m, criteria);
        let score_of = |s: &Stats| stats::score_gain(m, s, &criteria.weights);
        let derived = DerivedTerm::new(m, criteria, &shift);
        let problem = Problem::new(
            m,
            pool,
            criteria,
            &score_of,
            lo,
            hi,
            false,
            derived,
            &criteria.score_cap,
        )
        .ok()
        .filter(|_| !crossed);
        let mut stats = SearchStats::default();
        if let Some(p) = &problem {
            stats.candidates = p.candidates.clone();
            stats.branches = p.split().1;
        }
        Builds {
            problem,
            runes: pool.iter().map(|r| (r.slot, r.id)).collect(),
            offset: stats::score(m, &bare_sheet(m, criteria), &criteria.weights),
            queue: VecDeque::new(),
            after: None,
            cap: 16,
            exhausted: false,
            stats,
        }
    }
}

impl Builds {
    /// Écarte une rune des builds à venir, ceux déjà en file compris.
    pub fn ban(&mut self, id: RuneId) {
        let Some(i) = self.runes.iter().position(|r| r.1 == id) else {
            return;
        };
        if let Some(p) = &mut self.problem {
            p.banned[i] = true;
        }
        self.queue.retain(|h| !h.idx.contains(&i));
    }
}

impl Iterator for Builds {
    type Item = [RuneId; 6];

    fn next(&mut self) -> Option<[RuneId; 6]> {
        if self.queue.is_empty() && !self.exhausted {
            let p = self.problem.as_ref()?;
            let clock = Instant::now();
            let hits = p.next_batch(self.after, self.cap, self.offset, &mut self.stats);
            self.stats.elapsed += clock.elapsed();
            self.exhausted = hits.len() < self.cap;
            self.after = hits.last().copied().or(self.after);
            self.cap = (self.cap * 2).min(1 << 12);
            self.queue.extend(hits);
        }
        let hit = self.queue.pop_front()?;
        let mut build = hit.idx.map(|i| self.runes[i]);
        build.sort();
        Some(build.map(|(_, id)| id))
    }
}

/// Les min/max des critères, ramenés sur la somme runes + sets.
struct Limits {
    /// (stat, écart à la fiche sans runes) des minimums.
    lo: Vec<(usize, f64)>,
    /// Pareil pour les maximums.
    hi: Vec<(usize, f64)>,
    /// La fiche sans runes (bonus de vitesse compris), dont les écarts partent.
    shift: Stats,
    /// Un minimum dépasse le maximum de la même stat : aucun build possible.
    crossed: bool,
}

fn limits(m: &Monster, criteria: &BuildCriteria) -> Limits {
    let mut shift = bare_sheet(m, criteria);
    // Les contraintes deviennent des écarts à la fiche sans runes.
    shift[Sheet::Spd] += m.base[Sheet::Spd] * criteria.spd_bonus_pct / 100.0;
    // La vitesse arrondie x' = ceil(x) : x' ≥ v ⇔ x > ⌈v⌉ − 1, x' ≤ v ⇔ x ≤ ⌊v⌋ (à EPS près,
    // `ceil_speed` comprise ; la recherche compare à EPS près elle aussi).
    let spd_lo = |v: f64| stats::ceil_speed(v) - 1.0 + 3.0 * EPS;
    let spd_hi = |v: f64| (v + EPS).floor();
    let bounds = |b: &[Option<f64>; 8], spd: &dyn Fn(f64) -> f64| -> Vec<(usize, f64)> {
        (0..8)
            .filter_map(|i| {
                b[i].map(|v| {
                    let v = if i == Sheet::Spd as usize { spd(v) } else { v };
                    (i, v - shift[i])
                })
            })
            .collect()
    };
    let (lo, hi) = (
        bounds(&criteria.min, &spd_lo),
        bounds(&criteria.max, &spd_hi),
    );
    // Un minimum au-dessus du maximum de la même stat : aucun build, inutile de chercher.
    let crossed = lo
        .iter()
        .any(|&(i, v)| hi.iter().any(|&(j, w)| i == j && v > w + EPS));
    Limits {
        lo,
        hi,
        shift,
        crossed,
    }
}

/// Le meilleur build : `best_build` sans le chronomètre.
fn find_best(
    m: &Monster,
    pool: &[&Rune],
    criteria: &BuildCriteria,
    info: &mut SearchStats,
) -> SearchOutcome {
    let Limits {
        lo,
        hi,
        shift,
        crossed,
    } = limits(m, criteria);
    let weights = criteria.weights;
    let derived = DerivedTerm::new(m, criteria, &shift);
    let derived_lo = derived.as_ref().map_or(vec![], |d| d.lo.clone());

    let score_of = |s: &Stats| stats::score_gain(m, s, &weights);
    // Le score d'une fiche vaut l'objectif de ses runes et sets plus celui de la fiche nue (la
    // part dérivée est absolue).
    let offset = stats::score(m, &bare_sheet(m, criteria), &weights);
    let main = Problem::new(
        m,
        pool,
        criteria,
        &score_of,
        lo.clone(),
        hi.clone(),
        true,
        derived.clone(),
        &criteria.score_cap,
    );
    let found = main.map(|p| {
        info.candidates = p.candidates.clone();
        info.branches = p.split().1;
        if crossed {
            None
        } else {
            p.solve(f64::INFINITY, Some(offset), info)
        }
    });
    match found {
        Err(reason) => return SearchOutcome::NoBuild { reason },
        Ok(Some((_, idx))) => {
            let mut runes: Vec<&Rune> = idx.iter().map(|&i| pool[i]).collect();
            runes.sort_by_key(|r| r.slot);
            let score = objective(m, &with_gear(m, &runes, criteria), criteria);
            return SearchOutcome::Found {
                runes: std::array::from_fn(|k| runes[k].id),
                score,
            };
        }
        Ok(None) if lo.is_empty() && derived_lo.is_empty() => {
            return SearchOutcome::NoBuild {
                reason: NO_BUILD.into(),
            };
        }
        Ok(None) => {}
    }

    // Une relance par minimum, en parallèle : ce minimum devient l'objectif, sans les autres
    // minimums. Stats de fiche (index 0 à 7), puis stats dérivées (8 + `Derived`).
    let mins: Vec<(usize, f64)> = (0..8)
        .filter_map(|i| criteria.min[i].map(|v| (i, v)))
        .chain(derived_lo.iter().map(|&(i, v)| (8 + i, v)))
        .collect();
    let runs: Vec<Option<(f64, SearchStats)>> = mins
        .par_iter()
        .map(|&(i, _)| {
            let mut sub = SearchStats::default();
            if i >= 8 {
                // Une stat dérivée n'a pas de maximum : la relance va jusqu'au bout.
                let term = derived.clone().map(|d| d.only(i - 8));
                let none = |_: &Stats| 0.0;
                let p = Problem::new(
                    m,
                    pool,
                    criteria,
                    &none,
                    vec![],
                    hi.clone(),
                    true,
                    term,
                    &[None; 8],
                );
                let (value, _) = p.ok()?.solve(f64::INFINITY, None, &mut sub)?;
                return Some((value, sub));
            }
            let stat_of = |s: &Stats| s[i];
            // Sous un maximum de la même stat, l'atteindre suffit : rien ne fera mieux (pour
            // `SPD`, une valeur dont l'arrondi l'atteint).
            let stop = hi
                .iter()
                .find(|h| h.0 == i)
                .map_or(f64::INFINITY, |&(_, v)| {
                    if i == Sheet::Spd as usize {
                        v - 1.0 + 3.0 * EPS
                    } else {
                        v - EPS
                    }
                });
            let p = Problem::new(
                m,
                pool,
                criteria,
                &stat_of,
                vec![],
                hi.clone(),
                true,
                None,
                &[None; 8],
            );
            let (value, _) = p.ok()?.solve(stop, None, &mut sub)?;
            Some((value, sub))
        })
        .collect();
    let mut all = Vec::new();
    for (&(i, requested), run) in mins.iter().zip(runs) {
        let Some((value, sub)) = run else {
            return SearchOutcome::NoBuild {
                reason: NO_BUILD.into(),
            };
        };
        info.nodes += sub.nodes;
        info.pruned += sub.pruned;
        let (name, max) = if i >= 8 {
            // La relance rend la valeur dérivée elle-même, sur la fiche absolue.
            (Derived::ALL[i - 8].name(), value)
        } else if i == Sheet::Spd as usize {
            (Sheet::ALL[i].name(), stats::ceil_speed(shift[i] + value))
        } else {
            (Sheet::ALL[i].name(), shift[i] + value)
        };
        info.relaunches.push((name, max));
        all.push((name, requested, max));
    }
    let blocking: Vec<_> = all.iter().copied().filter(|b| b.2 < b.1 - EPS).collect();
    SearchOutcome::Impossible {
        blocking: if blocking.is_empty() { all } else { blocking },
    }
}

/// Majorant d'une stat dérivée log-concave (EHP, EHP_D, DMG d'une formule produit) : la
/// tangente de son logarithme au coin `x0` (max atteignable de chaque stat). Comme toute
/// complétion x reste sous ce coin et que la pente `a` (différence avant, ≤ la dérivée d'une
/// fonction concave) est positive, ln v(x) ≤ ln v(x0) + a·(x − x0). Le maximum de a·x se prend
/// slot par slot sur UNE rune : la borne ne mélange plus l'ATK d'une rune et le CD d'une autre.
#[derive(Clone)]
struct Tangent {
    log_v0: f64,
    a: Stats,
    /// a·x0.
    ax0: f64,
    /// Σ, des slots k à 6, du meilleur a·(stats) d'un candidat du slot.
    suf: [f64; 7],
}

/// Le terme dérivé de l'objectif d'un `Problem`, et les minimums dérivés.
#[derive(Clone)]
struct DerivedTerm {
    m: Monster,
    c: DerivedCriteria,
    /// La fiche sans runes, bonus de vitesse compris (`limits`) : fiche absolue = shift + écart.
    shift: Stats,
    /// (index `Derived`, minimum) ; `DMG` seulement avec un skill.
    lo: Vec<(usize, f64)>,
    /// Relance d'un minimum dérivé : l'objectif est cette valeur, sans poids.
    goal: Option<usize>,
    /// Un poids dérivé négatif : sa borne prend les stats minorées.
    negative: bool,
    /// Par stat dérivée, le majorant tangent s'il s'applique (posé par `with_tangents`).
    tangents: [Option<Tangent>; 3],
}

impl DerivedTerm {
    /// `None` sans critère dérivé : la recherche reste celle d'avant.
    fn new(m: &Monster, c: &BuildCriteria, shift: &Stats) -> Option<DerivedTerm> {
        if c.derived.is_empty() {
            return None;
        }
        let mut d = c.derived.clone();
        // ponytail: la propriété unique de la relique (floor(stat / X), non additive) n'entre pas
        // dans la recherche, qui ne voit que sa main (dans la fiche) ; `objective` et le rapport la
        // comptent. La tâche 6 la gère.
        d.gear.relic = None;
        let live = |i: usize| i != Derived::Dmg as usize || !d.uses.is_empty();
        Some(DerivedTerm {
            m: m.clone(),
            c: d.clone(),
            shift: *shift,
            lo: (0..3)
                .filter(|&i| live(i))
                .filter_map(|i| d.min[i].map(|v| (i, v)))
                .collect(),
            goal: None,
            negative: (0..3).any(|i| live(i) && d.weights[i] < 0.0),
            tangents: [None, None, None],
        })
    }

    /// Les valeurs avec une vitesse continue `SPD + 1` (≥ `ceil(SPD)`) : un majorant, affine en
    /// SPD, que la tangente peut borner.
    fn values_relaxed(&self, c: &DerivedCriteria, offsets: &Stats) -> [f64; 3] {
        let sheet: Stats = std::array::from_fn(|i| self.shift[i] + offsets[i]);
        c.values(&self.m, &sheet, sheet[Sheet::Spd] + 1.0)
    }

    /// Les critères restreints à un seul (use, cible), pour sa pente : `DMG` est une somme de
    /// ces termes, chacun log-concave.
    fn single_terms(&self) -> Vec<DerivedCriteria> {
        let mut out = Vec::new();
        for u in &self.c.uses {
            for foe in &u.foes {
                let mut c = self.c.clone();
                c.uses = vec![DamageUse {
                    skill: u.skill.clone(),
                    casts: u.casts,
                    foes: vec![foe.clone()],
                }];
                out.push(c);
            }
        }
        out
    }

    /// Pose les majorants tangents, une fois les candidats (`slots`, dans l'ordre d'exploration)
    /// et le coin `suf_max[0] + set0` connus.
    fn with_tangents(mut self, slots: &[Vec<Cand>], suf_max: &[Stats; 7], set0: &Stats) -> Self {
        self.tangents = [None, None, None];
        let x0: Stats = std::array::from_fn(|j| suf_max[0][j] + set0[j]);
        let v0 = self.values_relaxed(&self.c, &x0);
        // Chaque terme (use, cible) de `DMG` est log-concave : `terms` en donne les critères.
        let terms = self.single_terms();
        for d in Derived::ALL {
            let i = d as usize;
            let concave = match d {
                // La moyenne (1 + CR × CD) et le palier du cap de CR ne sont pas log-concaves :
                // borne du coin seule ; avec assume_crit le coup est toujours critique.
                // Les dégâts en plus (somme de termes) ne sont pas non plus log-concaves.
                Derived::Dmg => {
                    !self.c.uses.is_empty()
                        && self.c.assume_crit
                        && self.c.uses.iter().all(|u| u.skill.formula.is_log_concave())
                        && self.c.gear.mods.additional.iter().all(|&a| a == 0.0)
                }
                _ => true,
            };
            if !concave || v0[i] <= 0.0 {
                continue;
            }
            let log_v0 = v0[i].ln();
            // ponytail: la pente de ln(Σ termes) est majorée terme à terme : sur x ≤ x0, le plus petit
            // a_j de tous les termes borne chaque exponentielle, donc leur somme.
            let slope = |c: &DerivedCriteria, j: usize| {
                let mut x = x0;
                x[j] += 1.0;
                let base = self.values_relaxed(c, &x0)[i];
                let v = self.values_relaxed(c, &x)[i];
                if base > 0.0 && v > 0.0 {
                    (v.ln() - base.ln()).max(0.0)
                } else {
                    0.0
                }
            };
            let a: Stats = if d == Derived::Dmg {
                std::array::from_fn(|j| {
                    terms
                        .iter()
                        .filter(|c| self.values_relaxed(c, &x0)[i] > 0.0)
                        .map(|c| slope(c, j))
                        .fold(f64::INFINITY, f64::min)
                })
            } else {
                std::array::from_fn(|j| slope(&self.c, j))
            };
            let dot = |s: &Stats| (0..8).map(|j| a[j] * s[j]).sum::<f64>();
            let mut suf = [0.0; 7];
            for k in (0..slots.len().min(6)).rev() {
                let best = slots[k]
                    .iter()
                    .map(|c| dot(&c.stats))
                    .fold(f64::NEG_INFINITY, f64::max);
                suf[k] = suf[k + 1] + best;
            }
            self.tangents[i] = Some(Tangent {
                log_v0,
                ax0: dot(&x0),
                a,
                suf,
            });
        }
        self
    }

    /// Le terme de la relance du minimum dérivé `i`.
    fn only(self, i: usize) -> DerivedTerm {
        DerivedTerm {
            lo: vec![],
            goal: Some(i),
            negative: false,
            ..self
        }
    }

    /// `[DMG, EHP, EHP_D]` d'un écart (runes + sets) à la fiche sans runes.
    fn values(&self, offsets: &Stats) -> [f64; 3] {
        let sheet: Stats = std::array::from_fn(|i| self.shift[i] + offsets[i]);
        let speed = stats::ceil_speed(sheet[Sheet::Spd]);
        self.c.values(&self.m, &sheet, speed)
    }

    /// Le terme de l'objectif, sur `up` pour les poids positifs et `down` pour les négatifs.
    fn score(&self, up: &[f64; 3], down: &[f64; 3]) -> f64 {
        match self.goal {
            Some(i) => up[i],
            None => {
                let v = std::array::from_fn(|i| {
                    if self.c.weights[i] < 0.0 {
                        down[i]
                    } else {
                        up[i]
                    }
                });
                self.c.score(&v)
            }
        }
    }

    /// Les stats dont dépend un terme qui compte (poids ou minimum) : celles qu'il vaut mieux
    /// avoir hautes, puis basses (poids négatif).
    fn deps(&self) -> (Vec<usize>, Vec<usize>) {
        let (mut up, mut down) = (vec![], vec![]);
        for d in Derived::ALL {
            let i = d as usize;
            let w = match self.goal {
                Some(g) if g == i => 1.0,
                Some(_) => 0.0,
                None => self.c.weights[i],
            };
            let min = self.lo.iter().any(|b| b.0 == i);
            let used: Vec<Sheet> = match d {
                Derived::Dmg if self.c.uses.is_empty() => continue,
                Derived::Dmg => self
                    .c
                    .uses
                    .iter()
                    .flat_map(|u| u.skill.formula.vars())
                    .filter_map(|v| match v {
                        Var::Atk => Some(Sheet::Atk),
                        Var::Hp | Var::AttackCurHp | Var::AttackLossHp => Some(Sheet::Hp),
                        Var::Def => Some(Sheet::Def),
                        Var::Spd => Some(Sheet::Spd),
                        _ => None,
                    })
                    .chain(
                        [Sheet::Hp, Sheet::Atk, Sheet::Def, Sheet::Spd]
                            .into_iter()
                            .zip(self.c.gear.mods.additional)
                            .filter(|&(_, a)| a > 0.0)
                            .map(|(f, _)| f),
                    )
                    .chain([Sheet::Cd])
                    .chain((!self.c.assume_crit).then_some(Sheet::Cr))
                    .collect(),
                _ => vec![Sheet::Hp, Sheet::Def],
            };
            for f in used {
                if w > 0.0 || min {
                    up.push(f as usize);
                }
                if w < 0.0 {
                    down.push(f as usize);
                }
            }
        }
        (up, down)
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
    /// (avant, après) le filtre de dominance, par slot 1 à 6.
    candidates: Vec<(usize, usize)>,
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
    /// L'objectif est linéaire : sa pente par stat, et le plafond `hi` de chaque stat.
    grad: Stats,
    cap: Stats,
    /// Plafonds de score en écart à la fiche sans runes (infini sans plafond) : l'objectif
    /// d'une stat de pente positive s'arrête là.
    score_cap: Stats,
    /// Énumération : runes du pool (par index) écartées en cours de route (`Builds::ban`).
    banned: Vec<bool>,
    /// Terme dérivé de l'objectif et minimums dérivés ; `None` sans critère dérivé.
    derived: Option<DerivedTerm>,
}

#[derive(Clone)]
struct State {
    counts: [u8; 256],
    partial: Stats,
    value: f64,
    sets: [u8; 6],
    chosen: [usize; 6],
    /// Place de chaque candidat posé dans son slot : l'ordre d'exploration.
    pos: [u32; 6],
    /// Meilleur build de la branche (passe 1), ou le premier assez bon (passe 2).
    best: Option<(f64, [usize; 6])>,
    /// Énumération : les meilleurs builds vus par ce thread, le dernier dans l'ordre en tête.
    heap: BinaryHeap<Hit>,
    /// Index de la branche de tête, dans l'ordre d'exploration.
    branch: usize,
    nodes: u64,
    pruned: u64,
}

/// Une passe de `Problem::solve`, partagée entre les threads.
struct Pass {
    /// `None` : passe 1, le meilleur objectif (`best`, partagé). `Some(f)` : passe 2, le premier
    /// build, dans l'ordre d'exploration, dont l'objectif atteint `f`.
    floor: Option<f64>,
    best: AtomicU64,
    /// Passe 2 : la plus petite branche qui a trouvé.
    first: AtomicUsize,
    stop: f64,
    /// Passe 1 de la recherche principale : le score de la fiche nue, pour la progression.
    publish: Option<f64>,
    /// Énumération (`Builds`) : les `cap` premiers builds de l'ordre placés après `after`.
    collect: Option<(Option<Hit>, usize)>,
}

/// Un build dans l'ordre d'énumération : objectif décroissant, puis ordre d'exploration. Plus
/// petit = plus tôt ; `idx` ne compte pas dans l'ordre.
#[derive(Debug, Clone, Copy)]
struct Hit {
    total: f64,
    pos: [u32; 6],
    idx: [usize; 6],
}

impl Ord for Hit {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other
            .total
            .total_cmp(&self.total)
            .then(self.pos.cmp(&other.pos))
    }
}

impl PartialOrd for Hit {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Hit {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Hit {}

/// Un build trouvé par `Problem::solve`.
#[derive(Clone, Copy)]
struct Found {
    /// Branche de tête qui l'a trouvé.
    branch: usize,
    objective: f64,
    /// Indices dans le pool.
    idx: [usize; 6],
}

/// Ce qu'un ensemble de branches a donné.
#[derive(Clone, Copy)]
struct Tally {
    best: Option<Found>,
    nodes: u64,
    pruned: u64,
}

impl Tally {
    const EMPTY: Tally = Tally {
        best: None,
        nodes: 0,
        pruned: 0,
    };
}

/// f64 → u64 qui préserve l'ordre, scores négatifs compris (poids négatifs possibles). Jamais 0
/// (ce serait un NaN).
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
    // Objectif linéaire et terme dérivé à part : la plupart des appels n'ont pas le second.
    #[allow(clippy::too_many_arguments)]
    fn new(
        m: &Monster,
        pool: &[&Rune],
        c: &BuildCriteria,
        obj: &dyn Fn(&Stats) -> f64,
        lo: Vec<(usize, f64)>,
        hi: Vec<(usize, f64)>,
        dominance: bool,
        derived: Option<DerivedTerm>,
        score_cap: &[Option<f64>; 8],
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
            return Err("no set combination fits in 6 runes".into());
        }
        // Si chaque combinaison occupe les 6 runes, seules leurs runes servent, plus l'Intangible.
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
                    .filter(|(_, r)| !full || in_combos(r.set_id) || r.set_id == INTANGIBLE)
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
            return Err(format!("no rune fits slot {}", k + 1));
        }
        // Les slots les plus étroits d'abord : moins de branches près de la racine. L'ordre se
        // décide avant le filtre de dominance, pour que le filtre ne change pas le build retenu
        // parmi des égaux (le premier dans l'ordre d'exploration, voir `solve`).
        let mut order: Vec<usize> = (0..6).collect();
        order.sort_by_key(|&k| by_slot[k].len());
        // Les stats d'un terme dérivé comptent comme si elles avaient un minimum (ou un plafond,
        // sous un poids négatif) : le terme croît avec chacune.
        let (up, down) = match &derived {
            None => (lo.clone(), hi.clone()),
            Some(d) => {
                let (u, w) = d.deps();
                let extra = |v: Vec<usize>| v.into_iter().map(|i| (i, 0.0));
                (
                    lo.iter().copied().chain(extra(u)).collect(),
                    hi.iter().copied().chain(extra(w)).collect(),
                )
            }
        };
        // Plafonds de score : au-delà, une stat ne compte plus. Une rune ne domine alors une autre
        // que si elle a autant de ces stats et un objectif au moins égal sans elles.
        let fiche0 = bare_sheet(m, c);
        let unit = |i: usize| {
            let mut e = [0.0; 8];
            e[i] = 1.0;
            obj(&e)
        };
        let score_cap: Stats = std::array::from_fn(|i| match score_cap[i] {
            Some(v) if unit(i) > 0.0 => v - fiche0[i],
            _ => f64::INFINITY,
        });
        let capped_grad: Vec<(usize, f64)> = (0..8)
            .filter(|&i| score_cap[i].is_finite())
            .map(|i| (i, unit(i)))
            .collect();
        let up: Vec<(usize, f64)> = up
            .into_iter()
            .chain(capped_grad.iter().map(|&(i, _)| (i, 0.0)))
            .collect();
        let candidates: Vec<(usize, usize)> = by_slot
            .iter_mut()
            .map(|cands| {
                let before = cands.len();
                if dominance {
                    *cands = undominated(std::mem::take(cands), &up, &down, &capped_grad);
                }
                (before, cands.len())
            })
            .collect();
        let by_slot: Vec<Vec<Cand>> = order
            .into_iter()
            .map(|k| std::mem::take(&mut by_slot[k]))
            .collect();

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

        // Une stat dont chaque apport (runes, sets) est entier n'a que des sommes entières : ses
        // bornes s'arrondissent sans rien perdre (la vitesse sous un speed tune, surtout).
        let integral = |x: f64| (x - x.round()).abs() < EPS;
        let whole: [bool; 8] = std::array::from_fn(|i| {
            by_slot.iter().flatten().all(|c| integral(c.stats[i]))
                && present.iter().all(|&s| integral(set_stats[s][i]))
        });
        let mut lo = lo;
        let mut hi = hi;
        for (_, v) in lo.iter_mut().filter(|b| whole[b.0]) {
            *v = (*v - EPS).ceil();
        }
        for (_, v) in hi.iter_mut().filter(|b| whole[b.0]) {
            *v = (*v + EPS).floor();
        }
        let grad: Stats = std::array::from_fn(|i| {
            let mut e = [0.0; 8];
            e[i] = 1.0;
            obj(&e)
        });
        let mut cap = [f64::INFINITY; 8];
        for &(i, v) in &hi {
            cap[i] = cap[i].min(v);
        }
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

        let mut problem = Problem {
            banned: vec![false; pool.len()],
            slots: by_slot,
            candidates,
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
            grad,
            cap,
            score_cap,
            derived: None,
        };
        if let Some(d) = derived {
            let set0 = problem
                .set_bound(0, &[0; 256])
                .map_or([0.0; 8], |(_, ub)| ub);
            problem.derived = Some(d.with_tangents(&problem.slots, &problem.suf_max, &set0));
        }
        Ok(problem)
    }

    /// Slots fixés par chaque branche de tête (jusqu'à trois, assez pour que les threads
    /// finissent ensemble), et nombre de branches.
    fn split(&self) -> (usize, usize) {
        let (mut depth, mut count) = (0, 1);
        while depth < 3 && count < SPLIT {
            count *= self.slots[depth].len();
            depth += 1;
        }
        (depth, count)
    }

    /// Meilleur build : (objectif runes + sets, indices dans le pool). La recherche s'arrête dès
    /// qu'un build atteint `stop`. `publish` : score de la fiche nue, pour afficher le meilleur
    /// score dans la progression.
    ///
    /// Deux passes, pour un résultat qui ne dépend pas des threads. La passe 1 trouve le meilleur
    /// objectif M ; entre égaux, le build qu'elle garde dépend de quel thread finit d'abord. La
    /// passe 2 cherche le premier build, dans l'ordre d'exploration, qui atteint M (à EPS près)
    /// ou `stop`, sans dépasser la branche du build de la passe 1. Avec ce seuil connu d'avance,
    /// elle est courte, sauf quand beaucoup de builds sont à égalité (une vitesse coincée entre
    /// deux speed tunes) : il faut alors vérifier qu'aucune branche placée avant n'en contient.
    // ponytail: la passe 2 n'a que les bornes de la passe 1 ; une vitesse coincée entre deux
    // speed tunes la fait parcourir longtemps (Teon en GB12 : ~5 s). Borne plus fine sur les
    // sommes de SPD si une team passe la minute.
    fn solve(
        &self,
        stop: f64,
        publish: Option<f64>,
        info: &mut SearchStats,
    ) -> Option<(f64, [usize; 6])> {
        let pass = |floor, first| Pass {
            floor,
            best: AtomicU64::new(key(f64::NEG_INFINITY)),
            first: AtomicUsize::new(first),
            stop,
            publish: publish.filter(|_| floor.is_none()),
            collect: None,
        };
        let (depth, count) = self.split();
        // Seule la recherche principale (`publish`) compte dans la progression : passe 1 sur
        // toutes les branches, puis passe 2 jusqu'à celle du build de la passe 1.
        let track = publish.is_some();
        if track {
            PROGRESS.total.fetch_add(count as u64, Relaxed);
        }
        let combine = |a: Tally, b: Tally, better: fn(&Found, &Found) -> bool| Tally {
            best: match (a.best, b.best) {
                (Some(x), Some(y)) => Some(if better(&y, &x) { y } else { x }),
                (x, y) => x.or(y),
            },
            nodes: a.nodes + b.nodes,
            pruned: a.pruned + b.pruned,
        };
        // Chaque thread prend la prochaine branche, dans l'ordre : les meilleurs candidats
        // passent d'abord, et la passe 2 ne va guère au-delà de la première branche qui trouve.
        // Les compteurs restent locaux, additionnés à la fin.
        let run = |pass: &Pass, better: fn(&Found, &Found) -> bool| {
            let next = AtomicUsize::new(0);
            (0..rayon::current_num_threads())
                .into_par_iter()
                .with_max_len(1)
                .map(|_| {
                    let mut tally = Tally::EMPTY;
                    let mut since = 0;
                    loop {
                        let b = next.fetch_add(1, Relaxed);
                        if b >= count || b > pass.first.load(Relaxed) {
                            break;
                        }
                        let st = self.branch(b, depth, pass, BinaryHeap::new());
                        let found = st.best.map(|(objective, idx)| Found {
                            branch: b,
                            objective,
                            idx,
                        });
                        let here = Tally {
                            best: found,
                            nodes: st.nodes,
                            pruned: st.pruned,
                        };
                        tally = combine(tally, here, better);
                        // Par paquets : un compteur partagé touché à chaque branche ralentirait
                        // tout le monde.
                        since += 1;
                        if track && since == 64 {
                            PROGRESS.done.fetch_add(since, Relaxed);
                            since = 0;
                        }
                    }
                    if track {
                        PROGRESS.done.fetch_add(since, Relaxed);
                    }
                    tally
                })
                .reduce(|| Tally::EMPTY, |a, b| combine(a, b, better))
        };
        let one = run(&pass(None, usize::MAX), |y, x| y.objective > x.objective);
        // Une relance ne rend que sa valeur, que la passe 2 ne change pas.
        let two = one.best.filter(|_| track).map(|top| {
            PROGRESS.total.fetch_add(top.branch as u64 + 1, Relaxed);
            let floor = top.objective.min(stop + EPS) - EPS;
            run(&pass(Some(floor), top.branch), |y, x| y.branch < x.branch)
        });
        if track {
            // Les branches que la passe 2 n'a pas eu besoin d'ouvrir comptent comme faites.
            PROGRESS.done.store(PROGRESS.total.load(Relaxed), Relaxed);
        }
        for t in [Some(one), two].iter().flatten() {
            info.nodes += t.nodes;
            info.pruned += t.pruned;
        }
        if track {
            two.and_then(|t| t.best)
        } else {
            one.best
        }
        .map(|f| (f.objective, f.idx))
    }

    /// Les `cap` premiers builds de l'ordre d'énumération placés après `after`, dans l'ordre.
    /// Chaque thread garde ses `cap` meilleurs et élague sous le dernier : les `cap` premiers
    /// de tous sont parmi eux.
    fn next_batch(
        &self,
        after: Option<Hit>,
        cap: usize,
        offset: f64,
        info: &mut SearchStats,
    ) -> Vec<Hit> {
        let pass = Pass {
            floor: None,
            best: AtomicU64::new(key(f64::NEG_INFINITY)),
            first: AtomicUsize::new(usize::MAX),
            stop: f64::INFINITY,
            publish: Some(offset),
            collect: Some((after, cap)),
        };
        let (depth, count) = self.split();
        PROGRESS.total.fetch_add(count as u64, Relaxed);
        let next = AtomicUsize::new(0);
        let parts: Vec<(Vec<Hit>, u64, u64)> = (0..rayon::current_num_threads())
            .into_par_iter()
            .with_max_len(1)
            .map(|_| {
                let (mut heap, mut nodes, mut pruned) = (BinaryHeap::new(), 0, 0);
                let mut since = 0;
                loop {
                    let b = next.fetch_add(1, Relaxed);
                    if b >= count {
                        break;
                    }
                    let st = self.branch(b, depth, &pass, heap);
                    (heap, nodes, pruned) = (st.heap, nodes + st.nodes, pruned + st.pruned);
                    since += 1;
                    if since == 64 {
                        PROGRESS.done.fetch_add(since, Relaxed);
                        since = 0;
                    }
                }
                PROGRESS.done.fetch_add(since, Relaxed);
                (heap.into_vec(), nodes, pruned)
            })
            .collect();
        let mut hits = Vec::new();
        for (h, nodes, pruned) in parts {
            hits.extend(h);
            info.nodes += nodes;
            info.pruned += pruned;
        }
        hits.sort();
        hits.truncate(cap);
        hits
    }

    /// Branche de tête n° b : ses `depth` premiers slots fixés, puis la recherche en profondeur.
    /// Son état final : son build (s'il y en a un), ses nœuds et ses candidats élagués, et `heap`
    /// complété en énumération.
    fn branch(&self, b: usize, depth: usize, pass: &Pass, heap: BinaryHeap<Hit>) -> State {
        let mut pick = [0; 3];
        let mut rest = b;
        for k in (0..depth).rev() {
            pick[k] = rest % self.slots[k].len();
            rest /= self.slots[k].len();
        }
        let mut st = State {
            counts: [0; 256],
            partial: [0.0; 8],
            value: 0.0,
            sets: [0; 6],
            chosen: [0; 6],
            pos: [0; 6],
            best: None,
            heap,
            branch: b,
            nodes: 0,
            pruned: 0,
        };
        let mut open = true;
        for (k, &ci) in pick[..depth].iter().enumerate() {
            let c = &self.slots[k][ci];
            let ok = self.set_bound(k, &st.counts).is_some_and(|(ub_value, ub)| {
                let rest = self.suf_value[k + 1]
                    + ub_value
                    + self.derived_bound(k, &st.partial, None, &ub).0;
                self.admit(k, &st, c, rest, &ub, pass).is_ok()
            });
            if !ok {
                st.pruned += 1;
                open = false;
                break;
            }
            st.nodes += 1;
            st.push(k, c, ci);
        }
        if open {
            self.dfs(depth, &mut st, pass);
        }
        st
    }

    /// Faut-il poser `c` en slot k ? `Err(true)` : ni lui ni les suivants, moins bons (les
    /// candidats sont triés) ; `Err(false)` : pas lui.
    fn admit(
        &self,
        k: usize,
        st: &State,
        c: &Cand,
        rest: f64,
        set_ub: &Stats,
        pass: &Pass,
    ) -> Result<(), bool> {
        let bound = st.value + c.value + rest;
        if let Some((_, cap)) = pass.collect {
            // Énumération : il faut au moins égaler le dernier des `cap` gardés.
            let floor = match st.heap.peek() {
                Some(h) if st.heap.len() >= cap => h.total - EPS,
                _ => f64::NEG_INFINITY,
            };
            if bound < floor {
                return Err(true);
            }
            if self.banned[c.idx] || (c.set == INTANGIBLE && st.counts[J] > 0) {
                return Err(false);
            }
            let (derived, reach) = self.derived_bound(k + 1, &st.partial, Some(&c.stats), set_ub);
            if self.capped(k, &st.partial, c, set_ub) + derived < floor
                || !reach
                || !self.stats_ok(k, &st.partial, c, set_ub)
            {
                return Err(false);
            }
            return Ok(());
        }
        // Passe 1 : il faut battre le meilleur connu. Passe 2 : atteindre le seuil, tant que ni
        // cette branche ni une branche placée avant n'a trouvé.
        let (floor, tie) = match pass.floor {
            None => {
                let known = unkey(pass.best.load(Relaxed));
                if known >= pass.stop {
                    return Err(true);
                }
                (known, false)
            }
            Some(f) => {
                if st.best.is_some() || pass.first.load(Relaxed) < st.branch {
                    // La branche du build de la passe 1 elle-même reste à parcourir.
                    return Err(true);
                }
                (f, true)
            }
        };
        if if tie { bound < floor } else { bound <= floor } {
            return Err(true);
        }
        if c.set == INTANGIBLE && st.counts[J] > 0 {
            return Err(false);
        }
        let (derived, reach) = self.derived_bound(k + 1, &st.partial, Some(&c.stats), set_ub);
        let capped = self.capped(k, &st.partial, c, set_ub) + derived;
        if (if tie {
            capped < floor
        } else {
            capped <= floor + EPS
        }) || !reach
            || !self.stats_ok(k, &st.partial, c, set_ub)
        {
            return Err(false);
        }
        Ok(())
    }

    fn dfs(&self, k: usize, st: &mut State, pass: &Pass) {
        if k == 6 {
            self.leaf(st, pass);
            return;
        }
        let Some((ub_value, ub)) = self.set_bound(k, &st.counts) else {
            st.pruned += 1;
            return;
        };
        // Le terme dérivé, majoré sur tout ce qui reste à partir du slot k, vaut pour chaque
        // candidat du slot : l'arrêt sur le premier trop faible reste juste.
        let rest =
            self.suf_value[k + 1] + ub_value + self.derived_bound(k, &st.partial, None, &ub).0;
        for (i, c) in self.slots[k].iter().enumerate() {
            match self.admit(k, st, c, rest, &ub, pass) {
                Err(true) => {
                    st.pruned += 1;
                    break;
                }
                Err(false) => {
                    st.pruned += 1;
                    continue;
                }
                Ok(()) => {}
            }
            st.nodes += 1;
            let saved = (st.partial, st.value);
            st.push(k, c, i);
            self.dfs(k + 1, st, pass);
            (st.partial, st.value) = saved;
            st.counts[c.set as usize] -= 1;
        }
    }

    /// Borne haute de l'objectif une fois `c` posé en slot k, par stat : au plus son maximum
    /// atteignable, et au plus son plafond. Elle complète celle des meilleurs candidats par slot,
    /// qui ignore les plafonds.
    fn capped(&self, k: usize, partial: &Stats, c: &Cand, set_ub: &Stats) -> f64 {
        (0..8)
            .map(|i| {
                let g = self.grad[i];
                let now = partial[i] + c.stats[i];
                if g > 0.0 {
                    g * (now + self.suf_max[k + 1][i] + set_ub[i])
                        .min(self.cap[i])
                        .min(self.score_cap[i])
                } else {
                    // Les bonus de set ne baissent jamais une stat.
                    g * (now + self.suf_min[k + 1][i])
                }
            })
            .sum()
    }

    /// Borne haute du terme dérivé, et minimums dérivés encore atteignables, sur les stats
    /// majorées des slots à partir de `from` : `partial` (plus `c` s'il est posé), le maximum
    /// atteignable de chaque stat (bonus de set `set_ub` compris), plafonné. Les termes dérivés
    /// croissent avec chaque stat, poids linéaire négatif ou non. `(0, true)` sans terme dérivé :
    /// ce test seul reste dans les boucles chaudes.
    #[inline(always)]
    fn derived_bound(
        &self,
        from: usize,
        partial: &Stats,
        c: Option<&Stats>,
        set_ub: &Stats,
    ) -> (f64, bool) {
        match &self.derived {
            None => (0.0, true),
            Some(d) => self.derived_reach(d, from, partial, c, set_ub),
        }
    }

    #[inline(never)]
    fn derived_reach(
        &self,
        d: &DerivedTerm,
        from: usize,
        partial: &Stats,
        c: Option<&Stats>,
        set_ub: &Stats,
    ) -> (f64, bool) {
        let now = |i: usize| partial[i] + c.map_or(0.0, |s| s[i]);
        let mut up = d.values(&std::array::from_fn(|i| {
            (now(i) + self.suf_max[from][i] + set_ub[i]).min(self.cap[i])
        }));
        for (u, t) in up.iter_mut().zip(&d.tangents) {
            if let Some(t) = t {
                let placed: f64 = (0..8).map(|j| t.a[j] * (now(j) + set_ub[j])).sum();
                *u = u.min((t.log_v0 + placed + t.suf[from] - t.ax0).exp());
            }
        }
        let reach = d.lo.iter().all(|&(i, v)| up[i] >= v - EPS);
        // Sous un poids négatif, le terme se majore sur les stats minorées (bonus de set ≥ 0).
        let down = if d.negative {
            d.values(&std::array::from_fn(|i| now(i) + self.suf_min[from][i]))
        } else {
            up
        };
        (d.score(&up, &down), reach)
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
    /// ou `None` s'il n'en reste aucune. Un Intangible posé, ou encore possible, peut combler une
    /// pièce manquante de n'importe quel set.
    fn set_bound(&self, k: usize, counts: &[u8; 256]) -> Option<(f64, Stats)> {
        let placed = counts[J] > 0;
        let joker = u8::from(placed || self.avail[k][J] > 0);
        let mut out: Option<(f64, Stats)> = None;
        for combo in &self.combos {
            let (mut missing, mut spare) = (0, joker);
            let feasible = combo.need.iter().all(|&(s, n)| {
                let lack = n.saturating_sub(counts[s as usize]);
                missing += lack as usize;
                let short = lack.saturating_sub(self.avail[k][s as usize]);
                let ok = short <= spare;
                spare = spare.saturating_sub(short);
                ok
            });
            // Posé, l'Intangible comble une pièce sans prendre de slot.
            if !feasible || missing > 6 - k + usize::from(placed) {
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

    /// Objectif et fiche (écart à la fiche sans runes) d'une feuille avec ces comptes de pièces,
    /// terme dérivé compris, ou `None` si aucune combinaison n'est respectée.
    fn with_sets(&self, st: &State, counts: &[u8; 256]) -> Option<(f64, Stats)> {
        let ok = |s: u8, n: u8| counts[s as usize] >= n;
        if !self
            .combos
            .iter()
            .any(|c| c.need.iter().all(|&(s, n)| ok(s, n)))
        {
            return None;
        }
        let (mut total, mut sheet) = (st.value, st.partial);
        for (k, &s) in st.sets.iter().enumerate() {
            if st.sets[..k].contains(&s) {
                continue;
            }
            let n = (counts[s as usize] / self.pieces[s as usize]) as f64;
            if n > 0.0 {
                total += n * self.set_value[s as usize];
                for (f, b) in sheet.iter_mut().zip(self.set_stats[s as usize]) {
                    *f += n * b;
                }
            }
        }
        for ((&f, &cap), &g) in sheet.iter().zip(&self.score_cap).zip(&self.grad) {
            if f > cap {
                total -= g * (f - cap);
            }
        }
        if let Some(d) = &self.derived {
            let values = d.values(&sheet);
            total += d.score(&values, &values);
        }
        Some((total, sheet))
    }

    fn leaf(&self, st: &mut State, pass: &Pass) {
        let chosen = if st.counts[J] == 0 {
            self.with_sets(st, &st.counts)
        } else {
            // Comme en jeu (`stats::intangible_set`) : l'Intangible complète le seul set cassé,
            // et ne compte pour aucun s'il y en a plusieurs.
            let mut counts = st.counts;
            counts[J] = 0;
            let broken = |s: &u8| {
                *s != INTANGIBLE && !counts[*s as usize].is_multiple_of(self.pieces[*s as usize])
            };
            let mut sets = st.sets.iter().filter(|s| broken(s));
            if let Some(&s) = sets.next()
                && sets.all(|&x| x == s)
            {
                counts[s as usize] += 1;
            }
            self.with_sets(st, &counts)
        };
        let Some((total, sheet)) = chosen else {
            return;
        };
        if self.lo.iter().any(|&(i, v)| sheet[i] < v - EPS)
            || self.hi.iter().any(|&(i, v)| sheet[i] > v + EPS)
        {
            return;
        }
        // Minimums dérivés, sur la fiche du set retenu.
        if let Some(d) = self.derived.as_ref().filter(|d| !d.lo.is_empty()) {
            let values = d.values(&sheet);
            if d.lo.iter().any(|&(i, v)| values[i] < v - EPS) {
                return;
            }
        }
        if let Some((after, cap)) = pass.collect {
            let hit = Hit {
                total,
                pos: st.pos,
                idx: st.chosen,
            };
            if after.is_some_and(|a| hit <= a) {
                return;
            }
            if st.heap.len() < cap {
                st.heap.push(hit);
            } else if st.heap.peek().is_some_and(|last| hit < *last) {
                st.heap.pop();
                st.heap.push(hit);
            } else {
                return;
            }
            if let Some(offset) = pass.publish {
                PROGRESS.best.fetch_max(key(offset + total), Relaxed);
            }
            return;
        }
        match pass.floor {
            None => {
                if total <= unkey(pass.best.load(Relaxed)) {
                    return;
                }
                pass.best.fetch_max(key(total), Relaxed);
                if let Some(offset) = pass.publish {
                    PROGRESS.best.fetch_max(key(offset + total), Relaxed);
                }
            }
            Some(f) => {
                if total < f {
                    return;
                }
                pass.first.fetch_min(st.branch, Relaxed);
            }
        }
        st.best = Some((total, st.chosen));
    }
}

/// Branches de tête visées par recherche : assez pour que tous les threads restent occupés
/// jusqu'au bout, même si quelques branches pèsent lourd.
const SPLIT: usize = 1 << 14;

/// Les candidats (triés par objectif décroissant) qu'aucun candidat placé avant eux, du même
/// set, ne domine : objectif au moins égal (hors stats plafonnées, `capped`), au moins autant sur
/// chaque stat de `lo`, au plus autant sur chaque stat de `hi`. Un build qui utilise un candidat dominé marche aussi bien
/// avec son dominant : même set (Intangible à part, donc), même Intangible choisi (il ne
/// dépend que des sets), objectif et contraintes au moins aussi bons, et
/// il passe avant dans l'ordre d'exploration.
fn undominated(
    cands: Vec<Cand>,
    lo: &[(usize, f64)],
    hi: &[(usize, f64)],
    capped: &[(usize, f64)],
) -> Vec<Cand> {
    // L'objectif sans les stats plafonnées (pente, stat) : elles sont comparées à part, dans `lo`.
    let free = |c: &Cand| c.value - capped.iter().map(|&(i, g)| g * c.stats[i]).sum::<f64>();
    let mut kept: Vec<Cand> = Vec::with_capacity(cands.len());
    for c in cands {
        let dominated = kept.iter().any(|b| {
            b.set == c.set
                && free(b) >= free(&c)
                && lo.iter().all(|&(i, _)| b.stats[i] >= c.stats[i])
                && hi.iter().all(|&(i, _)| b.stats[i] <= c.stats[i])
        });
        if !dominated {
            kept.push(c);
        }
    }
    kept
}

impl State {
    fn push(&mut self, k: usize, c: &Cand, at: usize) {
        for i in 0..8 {
            self.partial[i] += c.stats[i];
        }
        self.value += c.value;
        self.counts[c.set as usize] += 1;
        self.sets[k] = c.set;
        self.chosen[k] = c.idx;
        self.pos[k] = at as u32;
    }
}
