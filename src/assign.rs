//! Répartition des runes entre les monstres des critères.

use std::collections::{HashMap, HashSet};

use rayon::prelude::*;

use crate::config::{self, Config, Mode, ResolvedMonster, RuneMode, SpeedTune, Team};
use crate::export::{Account, Monster, Rune};
use crate::gear::{self, Artifact, Loadout, Relic};
use crate::search::{
    self, Build, BuildCriteria, GearPool, PROGRESS, RuneId, SearchOutcome, SearchStats,
};
use crate::stats::{self, Sheet};
use crate::turns;

#[derive(Debug, Clone)]
pub struct Assignment {
    pub unit_id: u64,
    pub name: String,
    pub outcome: SearchOutcome,
    /// Critères passés à `best_build`, speed tunes compris (`spd_bonus_pct` y est), évalués sur
    /// l'équipement de `artifacts` et `relic` (`DerivedCriteria::gear`). Après `rebalance`, les
    /// bornes SPD des speed tunes sont celles de `solve_priority` (les tunes sont revérifiés sur
    /// les vitesses réelles, pas sur ces bornes).
    pub criteria: BuildCriteria,
    /// Runes portées à la fin : le build si `Found`, sinon les runes actuelles encore libres.
    pub runes: Vec<RuneId>,
    /// Artefacts portés à la fin : ceux du build si `Found`, sinon ceux en place.
    // ponytail: deux monstres peuvent recevoir le même artefact jusqu'à la tâche 7 (exclusivité).
    pub artifacts: Vec<u64>,
    /// Relique gravée à la fin : celle du build si `Found`, sinon celle en place.
    pub relic: Option<u64>,
    pub trace: Trace,
}

/// Ce que `--debug` montre d'un monstre (vide hors recherche).
#[derive(Debug, Clone, Default)]
pub struct Trace {
    /// D'où viennent les bornes SPD : « min 172 (TOML) », « max 178 car Teshar >= Teon + 1 ».
    pub speed_bounds: Vec<String>,
    pub search: SearchStats,
    /// Mode priorité : builds essayés, retours en arrière compris.
    pub tried: u64,
    /// Mode priorité : builds essayés rejetés par la vérification en avance (un suivant n'avait
    /// plus de build).
    pub rejected: u64,
}

/// Vitesse de combat d'un build (runes projetées, sets, Intangible compris) : voir
/// `stats::combat_speed`.
pub fn combat_speed(m: &Monster, runes: &[&Rune], c: &BuildCriteria) -> f64 {
    stats::combat_speed(m, &stats::sheet_with_intangible(m, runes), c.spd_bonus_pct)
}

/// Artefacts et reliques que la recherche peut donner : les artefacts non intangibles, hors ceux
/// des monstres exclus, et toutes les reliques (une relique sert à plusieurs monstres).
pub fn gear_pool<'a>(account: &'a Account, config: &Config) -> (Vec<&'a Artifact>, Vec<&'a Relic>) {
    let artifacts = account
        .artifacts
        .iter()
        .filter(|a| !a.intangible)
        .filter(|a| !a.owner.is_some_and(|o| config.excluded.contains(&o)))
        .collect();
    (artifacts, account.relics.iter().collect())
}

/// L'équipement d'une assignation, retrouvé dans le compte.
pub fn loadout<'a>(account: &'a Account, a: &Assignment) -> Loadout<'a> {
    loadout_of(account, &a.artifacts, a.relic)
}

/// L'équipement d'un build, retrouvé dans le compte.
fn loadout_of<'a>(account: &'a Account, artifacts: &[u64], relic: Option<u64>) -> Loadout<'a> {
    let mut out = Loadout::default();
    for (slot, id) in out.artifacts.iter_mut().zip(artifacts) {
        *slot = account.artifacts.iter().find(|a| a.id == *id);
    }
    out.relic = relic.and_then(|id| account.relics.iter().find(|r| r.id == id));
    out
}

/// Une `Assignment` : l'équipement du build trouvé, sinon celui en place, et les critères
/// évalués dessus.
fn assignment(
    account: &Account,
    t: &ResolvedMonster,
    outcome: SearchOutcome,
    runes: Vec<RuneId>,
    c: BuildCriteria,
) -> Assignment {
    let m = &t.monster;
    let loadout = match &outcome {
        SearchOutcome::Found { build, .. } => {
            let ids: Vec<u64> = build.artifacts.iter().flatten().copied().collect();
            loadout_of(account, &ids, build.relic)
        }
        _ => gear::equipped(account, m.unit_id),
    };
    Assignment {
        unit_id: m.unit_id,
        name: t.name.clone(),
        artifacts: loadout.artifacts.iter().flatten().map(|a| a.id).collect(),
        relic: loadout.relic.map(|r| r.id),
        criteria: search::with_loadout(m, &loadout, &c),
        outcome,
        runes,
        trace: Trace::default(),
    }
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

/// Les runes en place des monstres des critères, sans recherche, par priorité croissante. Un
/// monstre sans ses 6 runes ressort en `NoBuild`.
pub fn equipped_builds(account: &Account, config: &Config) -> Vec<Assignment> {
    let mut order: Vec<_> = config.targets.iter().collect();
    order.sort_by_key(|t| t.priority);
    order
        .into_iter()
        .map(|t| equipped_build(account, t))
        .collect()
}

/// Les runes et l'équipement en place d'un monstre, en `Assignment` ; `NoBuild` sans ses
/// 6 runes.
fn equipped_build(account: &Account, t: &ResolvedMonster) -> Assignment {
    let m = &t.monster;
    let mut equipped: Vec<&Rune> = account
        .runes
        .iter()
        .filter(|r| r.owner == Some(m.unit_id))
        .collect();
    equipped.sort_by_key(|r| r.slot);
    let loadout = gear::equipped(account, m.unit_id);
    let outcome = match <[&Rune; 6]>::try_from(&equipped[..]) {
        Ok(build) => SearchOutcome::Found {
            build: Build::with_loadout(build.map(|r| r.id), &loadout),
            score: search::build_score(m, &equipped, &loadout, &t.criteria),
        },
        Err(_) => SearchOutcome::NoBuild {
            reason: format!("{} of 6 runes equipped", equipped.len()),
        },
    };
    let runes = equipped.iter().map(|r| r.id).collect();
    assignment(account, t, outcome, runes, t.criteria.clone())
}

/// Répartition du mode de `config` : par priorité, puis `rebalance` en mode équilibré.
pub fn optimize(account: &Account, config: &Config) -> Vec<Assignment> {
    let out = solve_priority(account, config);
    match config.mode {
        Mode::Priority => out,
        Mode::Balanced => rebalance(account, config, out),
    }
}

/// Mode priorité, exact. Les monstres en `keep` gardent leurs runes, et ceux en `neglect`
/// dont les runes en place passent leurs critères aussi : ils n'apportent que des vitesses
/// fixes. Les autres (les `optimize` par priorité croissante, puis les `neglect`) sont traités
/// un par un : chacun reçoit le premier build, par score décroissant, qui laisse tous les
/// suivants respecter leurs critères, les speed tunes et la simulation de leur équipe (aucun
/// cut, boost décalé compris). Un `neglect` vise le build le plus modeste.
///
/// Recherche en profondeur : un monstre énumère ses builds (`search::Builds`) et, pour chacun,
/// les suivants cherchent les leurs ; le premier jeu complet trouvé est le résultat. Les
/// vitesses sont élaguées d'avance : un build n'est essayé que si sa vitesse de combat laisse
/// une issue sans cut à son équipe, les membres pas encore runés pris entre leur plus petite
/// vitesse et la plus grande qu'ils atteignent seuls. Avant de descendre, un build est rejeté
/// si l'un des suivants n'a plus de build (`Solver::followers_feasible`). Le dernier monstre ne fait qu'un
/// `best_build` par plage de vitesses permises.
///
/// Résultat dans l'ordre de traitement, les `keep` et `neglect` après les `optimize`.
// ponytail: un groupe sans solution complète est parcouru en entier avant le repli (le monstre
// bloqué prend son meilleur build sans regarder les suivants, et son équipe n'est plus
// simulée) ; la vérification en avance ne voit qu'un suivant à la fois, donc exponentiel si les
// runes manquent à plusieurs ensemble. Une borne de faisabilité par paire de monstres si ça
// arrive.
pub fn solve_priority(account: &Account, config: &Config) -> Vec<Assignment> {
    let mut order: Vec<&ResolvedMonster> = config.targets.iter().collect();
    order.sort_by_key(|t| (t.rune_mode != RuneMode::Optimize, t.priority));
    let (artifacts, relics) = gear_pool(account, config);
    let mut s = Solver {
        account,
        artifacts,
        relics,
        by_id: account.runes.iter().map(|r| (r.id, r)).collect(),
        base: pool(account, config),
        taken: HashSet::new(),
        speeds: HashMap::new(),
        ranges: HashMap::new(),
        teams: Vec::new(),
        memo: HashMap::new(),
        levels: Vec::new(),
        chosen: Vec::new(),
        traces: Vec::new(),
        labels: Vec::new(),
        at: Vec::new(),
        witness: Vec::new(),
        dead: Vec::new(),
        banned: Vec::new(),
    };
    let mut fixed: HashMap<u64, Assignment> = HashMap::new();
    for t in order.iter().filter(|t| t.rune_mode == RuneMode::Keep) {
        let a = equipped_build(account, t);
        s.pin(&t.monster, &a);
        fixed.insert(t.monster.unit_id, a);
    }

    // Les équipes à vérifier : celles qui ont un speed tune, un boost ou des ennemis simulés.
    // Les autres (un raid, par exemple) n'ont aucune contrainte de vitesse d'équipe.
    let checked: Vec<&Team> = config
        .teams
        .iter()
        .filter(|team| {
            let inside = |u: u64| team.members.contains(&u);
            !team.enemies.is_empty()
                || !team.boosts.is_empty()
                || config
                    .speed_tunes
                    .iter()
                    .any(|st| inside(st.faster) && inside(st.slower))
        })
        .collect();
    let in_checked = |u: u64| checked.iter().any(|team| team.members.contains(&u));

    // Vitesse max de chacun, seul : `best_build` sur la vitesse, aux mêmes critères. Sans build,
    // il est `Impossible` quoi qu'il arrive : il garde ses runes libres, et son équipe n'est
    // pas simulée. Hors équipe vérifiée, la vitesse max ne sert à rien : un build quelconque
    // suffit à prouver qu'il n'est pas `Impossible` (bien plus rapide sous un maximum de SPD).
    let mut alone: HashMap<u64, (SearchOutcome, SearchStats)> = HashMap::new();
    for t in order.iter().filter(|t| t.rune_mode != RuneMode::Keep) {
        let m = &t.monster;
        if !in_checked(m.unit_id) {
            PROGRESS.begin(format!("{}: any build", t.name));
            if search::any_build(m, &s.pool(), &s.gear(), &t.criteria)
                .0
                .is_none()
            {
                alone.insert(
                    m.unit_id,
                    search::best_build_stats(m, &s.pool(), &s.gear(), &t.criteria),
                );
            }
            continue;
        }
        PROGRESS.begin(format!("{}: max speed", t.name));
        if search::any_build(m, &s.pool(), &s.gear(), &t.criteria)
            .0
            .is_none()
        {
            alone.insert(
                m.unit_id,
                search::best_build_stats(m, &s.pool(), &s.gear(), &t.criteria),
            );
            continue;
        }
        // Vitesse max sans les minimums : une borne haute, rapide à trouver (prouver la vraie
        // vitesse max sous des minimums serrés prend des minutes). Elle ne fait que borner les
        // vitesses essayées ; chaque niveau tient ensuite ses minimums, et le retour en arrière
        // rattrape une borne trop large.
        let mut c = t.criteria.clone();
        c.weights = [0.0; 8];
        c.weights[Sheet::Spd] = 1.0;
        c.derived.weights = [0.0; 3];
        c.min = [None; 8];
        c.derived.min = [None; 3];
        // L'équipement ne donne pas de SPD : inutile de le chercher.
        let none = GearPool::default();
        if let SearchOutcome::Found { build, .. } =
            search::best_build_stats(m, &s.pool(), &none, &c).0
        {
            let floor = stats::combat_speed(m, &m.base, c.spd_bonus_pct);
            let lo = t.criteria.min[Sheet::Spd].map_or(floor, |v| stats::ceil_speed(v).max(floor));
            let hi = s.speed(m, &build.runes, &c);
            s.ranges.insert(m.unit_id, (lo as u32, hi as u32));
        }
    }
    for team in checked {
        let at = |u: u64| team.members.iter().position(|&m| m == u);
        let tunes = config
            .speed_tunes
            .iter()
            .filter_map(|st| Some((at(st.faster)?, at(st.slower)?, st.gap as u32)))
            .collect();
        s.teams.push(TeamCheck {
            team,
            tunes,
            enforced: !team.members.iter().any(|u| alone.contains_key(u)),
        });
    }

    // `neglect` : ses runes en place, si elles passent ses critères et laissent une issue à
    // son équipe.
    // ponytail: décidé d'avance ; sa vitesse fixée peut écarter une meilleure solution qui
    // l'aurait reruné.
    for t in order.iter().filter(|t| t.rune_mode == RuneMode::Neglect) {
        let m = &t.monster;
        if alone.contains_key(&m.unit_id) {
            continue;
        }
        let a = equipped_build(account, t);
        let SearchOutcome::Found { build, .. } = a.outcome else {
            continue;
        };
        let runes = build.runes;
        let loadout = gear::equipped(account, m.unit_id);
        let (worn_artifacts, worn_relic) = loadout_parts(&loadout);
        let worn = GearPool {
            artifacts: &worn_artifacts,
            relics: &worn_relic,
        };
        if score_and_speed(m, &t.criteria, &runes.map(|id| s.by_id[&id]), &worn).is_some()
            && s.speed_ok(m.unit_id, s.speed(m, &runes, &t.criteria) as u32)
        {
            s.pin(m, &a);
            fixed.insert(m.unit_id, a);
        }
    }

    s.levels = order
        .iter()
        .copied()
        .filter(|t| {
            let u = t.monster.unit_id;
            !fixed.contains_key(&u) && !alone.contains_key(&u)
        })
        .collect();
    s.chosen = vec![None; s.levels.len()];
    s.traces = vec![Trace::default(); s.levels.len()];
    s.at = vec![0; s.levels.len()];
    s.witness = vec![None; s.levels.len()];
    s.dead = vec![Vec::new(); s.levels.len()];
    s.labels = s
        .levels
        .iter()
        .enumerate()
        .map(|(k, t)| format!("{} {}/{}", t.name, k + 1, s.levels.len()))
        .collect();
    s.place_from(0);
    PROGRESS.begin("");

    let mut by_unit = fixed;
    for (a, trace) in s.chosen.into_iter().zip(s.traces) {
        if let Some(a) = a {
            by_unit.insert(a.unit_id, Assignment { trace, ..a });
        }
    }
    let taken: HashSet<RuneId> = by_unit.values().flat_map(|a| a.runes.clone()).collect();
    order
        .iter()
        .filter_map(|t| {
            let u = t.monster.unit_id;
            if let Some(a) = by_unit.remove(&u) {
                return Some(a);
            }
            let (outcome, search) = alone.remove(&u)?;
            // Il garde ses runes actuelles encore libres.
            let runes = account
                .runes
                .iter()
                .filter(|r| r.owner == Some(u) && !taken.contains(&r.id))
                .map(|r| r.id)
                .collect();
            Some(Assignment {
                trace: Trace {
                    search,
                    ..Trace::default()
                },
                ..assignment(account, t, outcome, runes, t.criteria.clone())
            })
        })
        .collect()
}

/// Une équipe, côté vitesses : ses speed tunes en positions dans `members` (rapide, lent,
/// écart), et si sa simulation contraint encore la recherche.
struct TeamCheck<'a> {
    team: &'a Team,
    tunes: Vec<(usize, usize, u32)>,
    enforced: bool,
}

/// Un état prouvé sans issue pour un niveau.
#[derive(Clone)]
struct DeadEnd {
    /// Runes prises qu'il pourrait porter.
    taken: Vec<RuneId>,
    /// Plage de vitesses permises ; `None` hors équipe.
    speeds: Option<(u32, u32)>,
}

/// L'état du mode priorité : runes prises, vitesses connues, et un niveau par monstre traité.
struct Solver<'a> {
    account: &'a Account,
    /// Artefacts et reliques de toutes les recherches (`gear_pool`).
    artifacts: Vec<&'a Artifact>,
    relics: Vec<&'a Relic>,
    by_id: HashMap<u64, &'a Rune>,
    /// Le pool de départ : il garde son ordre, donc l'ordre d'exploration, au fil des retours
    /// en arrière.
    base: Vec<&'a Rune>,
    taken: HashSet<RuneId>,
    /// Vitesse de combat des monstres fixés ou déjà runés.
    speeds: HashMap<u64, u32>,
    /// (plus petite, plus grande) vitesse de combat possible, seul, de chaque monstre traité.
    ranges: HashMap<u64, (u32, u32)>,
    teams: Vec<TeamCheck<'a>>,
    /// (équipe, vitesses connues des membres) → une issue sans cut existe.
    memo: HashMap<(usize, Vec<Option<u32>>), bool>,
    levels: Vec<&'a ResolvedMonster>,
    chosen: Vec<Option<Assignment>>,
    traces: Vec<Trace>,
    /// « Teshar 1/4 » de chaque niveau.
    labels: Vec<String>,
    /// N° du build en cours à chaque niveau, pour la progression.
    at: Vec<u64>,
    /// Vérification en avance, par niveau : les runes du dernier build trouvé et sa vitesse de
    /// combat.
    witness: Vec<Option<([RuneId; 6], u32)>>,
    /// Vérification en avance, par niveau : les états prouvés sans issue.
    dead: Vec<Vec<DeadEnd>>,
    /// Vérification en avance : runes à écarter de l'énumération du niveau en cours (`has_build`).
    banned: Vec<RuneId>,
}

impl<'a> Solver<'a> {
    fn gear(&self) -> GearPool<'_> {
        GearPool {
            artifacts: &self.artifacts,
            relics: &self.relics,
        }
    }

    fn pool(&self) -> Vec<&'a Rune> {
        self.base
            .iter()
            .copied()
            .filter(|r| !self.taken.contains(&r.id))
            .collect()
    }

    fn speed(&self, m: &Monster, runes: &[RuneId], c: &BuildCriteria) -> f64 {
        let worn: Vec<&Rune> = runes
            .iter()
            .filter_map(|id| self.by_id.get(id).copied())
            .collect();
        combat_speed(m, &worn, c)
    }

    /// Fixe un monstre sur `a` : ses runes sortent du pool, sa vitesse compte.
    fn pin(&mut self, m: &Monster, a: &Assignment) {
        self.taken.extend(&a.runes);
        let speed = self.speed(m, &a.runes, &a.criteria);
        self.speeds.insert(m.unit_id, speed as u32);
    }

    fn team_of(&self, unit_id: u64) -> Option<usize> {
        self.teams
            .iter()
            .position(|t| t.team.members.contains(&unit_id))
    }

    /// `unit_id` à `speed` laisse-t-il une issue sans cut à son équipe, speed tunes tenus ?
    fn speed_ok(&mut self, unit_id: u64, speed: u32) -> bool {
        let Some(ti) = self.team_of(unit_id) else {
            return true;
        };
        let team = &self.teams[ti];
        if !team.enforced {
            return true;
        }
        let known: Vec<Option<u32>> = team
            .team
            .members
            .iter()
            .map(|&u| {
                if u == unit_id {
                    Some(speed)
                } else {
                    self.speeds.get(&u).copied()
                }
            })
            .collect();
        if let Some(&ok) = self.memo.get(&(ti, known.clone())) {
            return ok;
        }
        let ranges: Vec<(u32, u32)> = team
            .team
            .members
            .iter()
            .map(|u| self.ranges.get(u).copied().unwrap_or((0, 0)))
            .collect();
        let ok = team
            .tunes
            .iter()
            .all(|&(f, s, gap)| match (known[f], known[s]) {
                (Some(a), Some(b)) => a >= b + gap,
                _ => true,
            })
            && cut_free_completion(team, &ranges, &mut known.clone());
        self.memo.insert((ti, known), ok);
        ok
    }

    /// Vitesses de combat permises au niveau k, triées : celles qui laissent une issue à son
    /// équipe. `None` hors équipe. Une équipe qui n'est plus simulée ne garde que ses speed
    /// tunes vers les monstres déjà runés.
    fn allowed_speeds(&mut self, k: usize) -> Option<Vec<u32>> {
        let u = self.levels[k].monster.unit_id;
        let ti = self.team_of(u)?;
        let (mut lo, mut hi) = self.ranges[&u];
        if self.teams[ti].enforced {
            return Some((lo..=hi).filter(|&v| self.speed_ok(u, v)).collect());
        }
        let team = &self.teams[ti];
        let speed = |i: usize| self.speeds.get(&team.team.members[i]).copied();
        let me = team.team.members.iter().position(|&m| m == u);
        for &(f, s, gap) in &team.tunes {
            if Some(f) == me
                && let Some(b) = speed(s)
            {
                lo = lo.max(b + gap);
            }
            if Some(s) == me
                && let Some(a) = speed(f)
            {
                hi = hi.min(a.saturating_sub(gap));
            }
        }
        Some((lo..=hi).collect())
    }

    /// Critères de recherche du niveau k.
    fn criteria(&self, k: usize) -> BuildCriteria {
        let t = self.levels[k];
        let mut c = t.criteria.clone();
        // ponytail: le build « le plus modeste » d'un `neglect` = poids −1 sur les 8 stats, le
        // moins de rolls ; il ne sait pas quelles runes les autres voudraient plus tard.
        if t.rune_mode == RuneMode::Neglect {
            c.weights = [-1.0; 8];
            c.derived.weights = [0.0; 3];
            c.gear.dmg = None;
            c.gear.named.clear();
        }
        c
    }

    /// Progression courte, pour tenir sur une ligne de terminal : le niveau en cours et ceux déjà
    /// revenus en arrière, « Luna 3/4 (retours : Teshar n°3) ».
    fn progress(&mut self, k: usize, tried: u64) {
        self.at[k] = tried;
        let back: Vec<String> = (0..k)
            .filter(|&i| self.at[i] > 1)
            .map(|i| {
                format!(
                    "{} n°{}",
                    self.labels[i]
                        .rsplit_once(' ')
                        .map_or(&*self.labels[i], |(n, _)| n),
                    self.at[i]
                )
            })
            .collect();
        let mut label = self.labels[k].clone();
        if !back.is_empty() {
            label += &format!(" (backtracked: {})", back.join(", "));
        }
        PROGRESS.begin(label);
    }

    /// Vérification en avance : chacun des niveaux après k a-t-il encore un build dans le pool
    /// restant, vitesse entre la plus petite et la plus grande permises ? C'est nécessaire pour
    /// que les niveaux suivants aboutissent : le pool et les vitesses permises ne font que
    /// rétrécir en descendant.
    fn followers_feasible(&mut self, k: usize) -> bool {
        (k + 1..self.levels.len()).all(|j| self.has_build(j, k))
    }

    /// Le niveau j a-t-il encore un build ? Recherche « existe-t-il », avec dominance. Son
    /// dernier build trouvé, s'il reste libre et dans les vitesses permises, suffit ; un état
    /// déjà prouvé sans issue (moins de runes prises parmi celles qu'il pourrait porter, des
    /// vitesses permises plus larges) n'est pas revérifié. Un échec retient le moins de runes
    /// possible du build du niveau k : chaque rune dont le retour au pool ne suffit pas à rouvrir
    /// le niveau j sort de l'état mémorisé, qui sert alors aux autres builds du niveau k.
    fn has_build(&mut self, j: usize, k: usize) -> bool {
        let span = match self.allowed_speeds(j) {
            Some(a) => match (a.first(), a.last()) {
                (Some(&lo), Some(&hi)) => Some((lo, hi)),
                _ => return false,
            },
            None => None,
        };
        let inside = |v: u32| span.is_none_or(|(lo, hi)| (lo..=hi).contains(&v));
        if let Some((runes, v)) = self.witness[j]
            && inside(v)
            && runes.iter().all(|id| !self.taken.contains(id))
        {
            return true;
        }
        let wider = |s: Option<(u32, u32)>| match (span, s) {
            (Some((lo, hi)), Some((a, b))) => a <= lo && hi <= b,
            _ => true,
        };
        if self.dead[j]
            .iter()
            .any(|d| wider(d.speeds) && d.taken.iter().all(|id| self.taken.contains(id)))
        {
            return false;
        }
        let mut c = self.criteria(j);
        if let Some((lo, hi)) = span {
            config::tighten_min(&mut c, lo as f64);
            config::tighten_max(&mut c, hi as f64);
        }
        let m = &self.levels[j].monster;
        let (found, stats) = search::any_build(m, &self.pool(), &self.gear(), &c);
        self.traces[j].search.add(stats);
        if let Some(build) = found {
            let v = self.speed(m, &build.runes, &c) as u32;
            self.witness[j] = Some((build.runes, v));
            return true;
        }
        let mine: Vec<RuneId> = self.chosen[k].as_ref().map_or(Vec::new(), |a| {
            a.runes
                .iter()
                .copied()
                .filter(|id| self.by_id.get(id).is_some_and(|r| fits_main_stats(&c, r)))
                .collect()
        });
        let mut freed = Vec::new();
        for &id in &mine {
            self.taken.remove(&id);
            let (found, stats) = search::any_build(m, &self.pool(), &self.gear(), &c);
            self.traces[j].search.add(stats);
            if found.is_some() {
                self.taken.insert(id);
            } else {
                freed.push(id);
            }
        }
        // Une seule rune du build en cause : sans elle, aucun build du niveau k ne laisse
        // d'issue au niveau j si l'état reste sans issue avec les vitesses permises d'avant le
        // niveau k. Elle sort alors de son énumération.
        let mut span = span;
        if let [x] = mine[..]
            && !freed.contains(&x)
        {
            let u = self.levels[k].monster.unit_id;
            let speed = self.speeds.remove(&u);
            let before = self.allowed_speeds(j);
            if let Some(v) = speed {
                self.speeds.insert(u, v);
            }
            let before = before.map(|a| a.first().copied().zip(a.last().copied()));
            // La plage d'avant le niveau k contient l'actuelle (non vide) : `Some(None)` n'arrive
            // pas. Égale à l'actuelle, l'échec ci-dessus vaut déjà pour elle.
            let before = before.flatten();
            let closed = before == span || {
                let mut c = self.criteria(j);
                if let Some((lo, hi)) = before {
                    config::tighten_min(&mut c, lo as f64);
                    config::tighten_max(&mut c, hi as f64);
                }
                let (found, stats) = search::any_build(m, &self.pool(), &self.gear(), &c);
                self.traces[j].search.add(stats);
                found.is_none()
            };
            if closed {
                span = before;
                self.banned.push(x);
            }
        }
        let ids = self
            .taken
            .iter()
            .copied()
            .filter(|id| self.by_id.get(id).is_some_and(|r| fits_main_stats(&c, r)))
            .collect();
        self.taken.extend(freed);
        self.dead[j].push(DeadEnd {
            taken: ids,
            speeds: span,
        });
        false
    }

    /// Pose un résultat au niveau k : ses runes sortent du pool, sa vitesse compte.
    fn place(
        &mut self,
        k: usize,
        outcome: SearchOutcome,
        runes: Vec<RuneId>,
        c: BuildCriteria,
        allowed: &Option<Vec<u32>>,
    ) {
        let t = self.levels[k];
        let mut speed_bounds: Vec<String> = [("min", &t.criteria.min), ("max", &t.criteria.max)]
            .into_iter()
            .filter_map(|(side, b)| b[Sheet::Spd].map(|v| format!("{side} {v} (TOML)")))
            .collect();
        if let Some(a) = allowed {
            speed_bounds.push(format!(
                "allowed by the speed tunes and the simulation: {}",
                ranges_text(a)
            ));
        }
        self.traces[k].speed_bounds = speed_bounds;
        self.taken.extend(&runes);
        let speed = self.speed(&t.monster, &runes, &c);
        self.speeds.insert(t.monster.unit_id, speed as u32);
        self.chosen[k] = Some(assignment(self.account, t, outcome, runes, c));
    }

    fn unplace(&mut self, k: usize) {
        if let Some(a) = self.chosen[k].take() {
            for id in &a.runes {
                self.taken.remove(id);
            }
            self.speeds.remove(&a.unit_id);
        }
    }

    /// Les niveaux k et suivants, avec le repli décrit dans `solve_priority`.
    fn place_from(&mut self, k: usize) {
        if k == self.levels.len() || self.try_place_from(k) {
            return;
        }
        let m = &self.levels[k].monster;
        if let Some(ti) = self.team_of(m.unit_id) {
            self.teams[ti].enforced = false;
        }
        let allowed = self.allowed_speeds(k);
        let mut c = self.criteria(k);
        if let Some(a) = &allowed {
            // Bornes croisées si les speed tunes se contredisent : `Impossible`.
            let (lo, hi) = self.ranges[&m.unit_id];
            config::tighten_min(&mut c, a.first().map_or(hi + 1, |&v| v) as f64);
            config::tighten_max(&mut c, a.last().map_or(lo.saturating_sub(1), |&v| v) as f64);
        }
        self.progress(k, 1);
        let (outcome, stats) = search::best_build_stats(m, &self.pool(), &self.gear(), &c);
        self.traces[k].search.add(stats);
        let runes = match &outcome {
            SearchOutcome::Found { build, .. } => build.runes.to_vec(),
            // Il garde ses runes actuelles encore libres.
            _ => {
                let mut ids: Vec<RuneId> = self
                    .by_id
                    .values()
                    .filter(|r| r.owner == Some(m.unit_id) && !self.taken.contains(&r.id))
                    .map(|r| r.id)
                    .collect();
                ids.sort();
                ids
            }
        };
        self.place(k, outcome, runes, c, &allowed);
        self.place_from(k + 1);
    }

    /// Les niveaux k et suivants ont-ils tous un build ? Si oui, ils sont posés.
    fn try_place_from(&mut self, k: usize) -> bool {
        let Some(&t) = self.levels.get(k) else {
            return true;
        };
        let m = &t.monster;
        let allowed = self.allowed_speeds(k);
        let mut c = self.criteria(k);
        if let Some(a) = &allowed {
            let (Some(&lo), Some(&hi)) = (a.first(), a.last()) else {
                return false;
            };
            config::tighten_min(&mut c, lo as f64);
            config::tighten_max(&mut c, hi as f64);
        }
        let pool = self.pool();

        if k + 1 == self.levels.len() {
            // Personne après lui : son meilleur build sur chaque plage de vitesses permises.
            self.progress(k, 1);
            let spans = match &allowed {
                Some(a) => contiguous_ranges(a).into_iter().map(Some).collect(),
                None => vec![None],
            };
            let mut best: Option<(f64, Build)> = None;
            for span in spans {
                let mut c = c.clone();
                if let Some((lo, hi)) = span {
                    config::tighten_min(&mut c, lo as f64);
                    config::tighten_max(&mut c, hi as f64);
                }
                let (outcome, stats) = search::best_build_stats(m, &pool, &self.gear(), &c);
                self.traces[k].search.add(stats);
                if let SearchOutcome::Found { build, score } = outcome
                    && best.is_none_or(|b| score > b.0 + EPS)
                {
                    best = Some((score, build));
                }
            }
            let Some((score, build)) = best else {
                return false;
            };
            self.traces[k].tried += 1;
            let found = SearchOutcome::Found { build, score };
            self.place(k, found, build.runes.to_vec(), c, &allowed);
            return true;
        }

        let mut builds = search::Builds::new(m, &pool, &self.gear(), &c);
        let mut tried = 0;
        loop {
            self.progress(k, tried + 1);
            let Some(build) = builds.next() else {
                break;
            };
            let runes = build.runes;
            let speed = self.speed(m, &runes, &c) as u32;
            if allowed
                .as_ref()
                .is_some_and(|a| a.binary_search(&speed).is_err())
            {
                continue;
            }
            tried += 1;
            self.traces[k].tried += 1;
            let worn = runes.map(|id| self.by_id[&id]);
            let loadout = self.gear().loadout(&build);
            let score = search::build_score(m, &worn, &loadout, &c);
            let found = SearchOutcome::Found { build, score };
            self.place(k, found, runes.to_vec(), c.clone(), &allowed);
            if !self.followers_feasible(k) {
                self.traces[k].rejected += 1;
                for id in std::mem::take(&mut self.banned) {
                    builds.ban(id);
                }
            } else if self.try_place_from(k + 1) {
                break;
            }
            self.unplace(k);
        }
        self.traces[k].search.add(builds.stats);
        self.chosen[k].is_some()
    }
}

/// Complète les vitesses inconnues (`None`) de l'équipe dans `ranges`, speed tunes tenus, jusqu'à
/// une simulation sans cut. `speeds` revient tel quel.
// ponytail: énumération exhaustive du produit des fourchettes des membres pas encore runés (~70^4
// simulations pour une vitesse sans issue à 5 membres) ; élaguer par monotonie ou mémoriser les
// échecs si plusieurs membres restent inconnus.
fn cut_free_completion(
    team: &TeamCheck,
    ranges: &[(u32, u32)],
    speeds: &mut [Option<u32>],
) -> bool {
    let Some(i) = speeds.iter().position(Option::is_none) else {
        let all: Vec<u32> = speeds.iter().flatten().copied().collect();
        return turns::cut_free(team.team, &all);
    };
    let (lo, hi) = ranges[i];
    for v in lo..=hi {
        speeds[i] = Some(v);
        let tunes = team
            .tunes
            .iter()
            .filter(|&&(f, s, _)| f == i || s == i)
            .all(|&(f, s, gap)| match (speeds[f], speeds[s]) {
                (Some(a), Some(b)) => a >= b + gap,
                _ => true,
            });
        if tunes && cut_free_completion(team, ranges, speeds) {
            speeds[i] = None;
            return true;
        }
    }
    speeds[i] = None;
    false
}

/// La rune passe-t-elle les main stats imposées de `c` dans son slot ?
fn fits_main_stats(c: &BuildCriteria, r: &Rune) -> bool {
    let mains = match r.slot {
        2 => &c.slot2,
        4 => &c.slot4,
        6 => &c.slot6,
        _ => return true,
    };
    mains.is_empty() || mains.contains(&r.main.stat)
}

/// Plages contiguës d'une liste triée : [1, 2, 3, 7] → [(1, 3), (7, 7)].
fn contiguous_ranges(values: &[u32]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &v in values {
        match out.last_mut() {
            Some(r) if r.1 + 1 == v => r.1 = v,
            _ => out.push((v, v)),
        }
    }
    out
}

/// « 197–204, 206 », ou « aucune ».
fn ranges_text(values: &[u32]) -> String {
    let parts: Vec<String> = contiguous_ranges(values)
        .into_iter()
        .map(|(a, b)| {
            if a == b {
                a.to_string()
            } else {
                format!("{a}–{b}")
            }
        })
        .collect();
    if parts.is_empty() {
        "none".into()
    } else {
        parts.join(", ")
    }
}

/// Tolérance des comparaisons de stats et d'objectif.
const EPS: f64 = 1e-9;

/// Mode équilibré, depuis le résultat de `solve_priority` (ordre de priorité). Maximise
/// Σ (N − rang + 1) × score relatif, où rang est la position (1 = le plus prioritaire) après tri
/// par `priority`, et le score relatif le score divisé par celui de `best_build` sur le pool
/// complet, seul (`ResolvedMonster.criteria`). Mouvements : échanger les runes d'un slot entre deux
/// monstres, puis remplacer une rune par une rune libre du pool. Un mouvement n'est gardé que si
/// les builds touchés respectent leurs critères, que les speed tunes et les équipes sans cut le
/// restent, et que l'objectif augmente strictement. Seuls les monstres en `optimize` avec un
/// build (dans `out` et seul) bougent ; N est leur nombre.
// ponytail: recherche locale (premier mouvement améliorant, 100 passages max), pas d'optimum
// global ; un speed tune déjà cassé, ou une équipe déjà coupée, n'est pas revérifié.
pub fn rebalance(account: &Account, config: &Config, mut out: Vec<Assignment>) -> Vec<Assignment> {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let full = pool(account, config);
    let (artifacts, relics) = gear_pool(account, config);
    let target = |unit_id: u64| {
        config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == unit_id)
            .expect("assignment of a monster from the criteria")
    };
    let n = out
        .iter()
        .filter(|a| target(a.unit_id).rune_mode == RuneMode::Optimize)
        .count();
    PROGRESS.begin("Balanced mode");

    let solo: Vec<Option<f64>> = out
        .par_iter()
        .map(|a| {
            let t = target(a.unit_id);
            if t.rune_mode != RuneMode::Optimize {
                return None;
            }
            let gear = GearPool {
                artifacts: &artifacts,
                relics: &relics,
            };
            match (
                &a.outcome,
                search::best_build(&t.monster, &full, &gear, &t.criteria),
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
    // (index dans `out`, poids (N − rang + 1) ÷ score seul, runes par slot, score, build).
    let mut parts: Vec<(usize, f64, [RuneId; 6], f64, Build)> = Vec::new();
    for (i, s) in solo.iter().enumerate() {
        let (Some(s), SearchOutcome::Found { build, score }) = (s, &out[i].outcome) else {
            continue;
        };
        parts.push((i, (n - i) as f64 / s, build.runes, *score, *build));
    }
    // Chacun garde l'équipement que `solve_priority` lui a donné (ou en retire une pièce si ses
    // nouvelles runes s'en passent mieux) : seules ses runes s'échangent.
    // ponytail: le mode équilibré n'échange pas d'artefact ni de relique entre monstres.
    let worn: Vec<(Vec<&Artifact>, Vec<&Relic>)> = out
        .iter()
        .map(|a| loadout_parts(&loadout_of(account, &a.artifacts, a.relic)))
        .collect();
    let gear_of = |i: usize| GearPool {
        artifacts: &worn[i].0,
        relics: &worn[i].1,
    };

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
    let cut_free = |team: &Team, speeds: &HashMap<u64, f64>| {
        let s: Vec<u32> = team.members.iter().map(|u| speeds[u] as u32).collect();
        turns::cut_free(team, &s)
    };
    let teams: Vec<&Team> = config
        .teams
        .iter()
        .filter(|t| cut_free(t, &speeds))
        .collect();
    let used: HashSet<RuneId> = out.iter().flat_map(|a| a.runes.iter().copied()).collect();
    let mut free: Vec<&Rune> = full.into_iter().filter(|r| !used.contains(&r.id)).collect();

    // Applique les nouveaux builds si tout tient et que l'objectif monte ; sinon ne touche rien.
    let mut try_move = |parts: &mut [(usize, f64, [RuneId; 6], f64, Build)],
                        moves: &[(usize, [RuneId; 6])]| {
        let mut done = Vec::new();
        let mut gain = 0.0;
        for &(p, runes) in moves {
            let (i, w, _, old, _) = parts[p];
            let t = target(out[i].unit_id);
            let worn = runes.map(|id| by_id[&id]);
            let Some((score, speed, build)) =
                score_and_speed(&t.monster, &t.criteria, &worn, &gear_of(i))
            else {
                return false;
            };
            gain += w * (score - old);
            done.push((p, runes, score, speed, build));
        }
        let saved: Vec<(u64, f64)> = done
            .iter()
            .map(|d| {
                let u = out[parts[d.0].0].unit_id;
                (u, speeds.insert(u, d.3).unwrap_or_default())
            })
            .collect();
        if gain <= EPS
            || !tunes.iter().all(|st| holds(st, &speeds))
            || !teams.iter().all(|t| cut_free(t, &speeds))
        {
            speeds.extend(saved);
            return false;
        }
        for (p, runes, score, _, build) in done {
            parts[p].2 = runes;
            parts[p].3 = score;
            parts[p].4 = build;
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

    for (i, _, runes, score, build) in parts {
        let t = target(out[i].unit_id);
        let found = SearchOutcome::Found { build, score };
        let c = out[i].criteria.clone();
        let trace = std::mem::take(&mut out[i].trace);
        out[i] = Assignment {
            trace,
            ..assignment(account, t, found, runes.to_vec(), c)
        };
    }
    PROGRESS.begin("");
    out
}

/// Score, vitesse de combat et build (équipement retenu compris) de ces 6 runes, ou `None`
/// s'ils sortent des critères : `best_build` sur ces seules runes et cet équipement, pour garder
/// les règles au même endroit.
fn score_and_speed(
    m: &Monster,
    c: &search::BuildCriteria,
    runes: &[&Rune; 6],
    gear: &GearPool,
) -> Option<(f64, f64, Build)> {
    match search::best_build(m, runes, gear, c) {
        SearchOutcome::Found { build, score } => Some((score, combat_speed(m, runes, c), build)),
        _ => None,
    }
}

/// Les artefacts et la relique d'un équipement, en listes (pour un `GearPool`).
fn loadout_parts<'a>(loadout: &Loadout<'a>) -> (Vec<&'a Artifact>, Vec<&'a Relic>) {
    (
        loadout.artifacts.iter().flatten().copied().collect(),
        loadout.relic.into_iter().collect(),
    )
}
