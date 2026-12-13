//! Répartition des runes entre les monstres des critères.

use std::collections::{HashMap, HashSet};

use rayon::prelude::*;

use crate::bestiary::Bestiary;
use crate::combat::{self, CombatPlan, Failure, Member, Run, Target};
use crate::config::{self, Config, CriteriaFile, Mode, ResolvedMonster, RuneMode, SpeedTune, Team};
use crate::dungeons::{Dungeons, Floor};
use crate::export::{Account, Monster, Rune};
use crate::gear::{self, Artifact, DmgMods, Loadout, Relic, RelicBonus, RelicProperty};
use crate::report;
use crate::search::{
    self, Build, BuildCriteria, GearPool, PROGRESS, RuneId, STOP, STOPPED_REASON, SearchOutcome,
    SearchStats,
};
use crate::skills::Skills;
use crate::stats::{self, Sheet, Stats};
use crate::turns;

#[derive(Debug, Clone)]
pub struct Assignment {
    pub unit_id: u64,
    pub name: String,
    /// L'équipe de la cible (`ResolvedMonster::team`, index dans `Config::teams`) : un monstre a
    /// un build par équipe.
    pub team: Option<usize>,
    pub outcome: SearchOutcome,
    /// Critères passés à `best_build`, speed tunes compris (`spd_bonus_pct` y est), évalués sur
    /// l'équipement de `artifacts` et `relic` (`DerivedCriteria::gear`). Après `rebalance`, les
    /// bornes SPD des speed tunes sont celles de `solve_priority` (les tunes sont revérifiés sur
    /// les vitesses réelles, pas sur ces bornes).
    pub criteria: BuildCriteria,
    /// Runes portées à la fin : le build si `Found`, sinon les runes actuelles encore libres.
    pub runes: Vec<RuneId>,
    /// Artefacts portés à la fin : ceux du build si `Found`, sinon ceux en place encore libres.
    /// Exclusifs comme les runes : deux monstres n'ont jamais le même.
    pub artifacts: Vec<u64>,
    /// Relique gravée à la fin : celle du build si `Found`, sinon celle en place. Une relique
    /// sert à plusieurs monstres : jamais prise.
    pub relic: Option<u64>,
    /// Builds proposés (`ResolvedMonster::proposals` > 1, voir `propose`) : le build affecté,
    /// puis les meilleurs dont la paire d'artefacts diffère. Vide sinon.
    pub proposals: Vec<Build>,
    /// Contrainte de kill (`optimize` avec un `KillCheck`) : ce que la simulation de son équipe
    /// reproche aux builds retenus, « wave 2: missing 4 210 damage on Kuhn » ; `None` si elle
    /// passe, ou hors équipe vérifiée. Le même texte sur chaque membre de l'équipe.
    pub kill: Option<String>,
    /// Le calcul a été arrêté (`search::STOP`) avant ou pendant la recherche de ce monstre : son
    /// build n'est pas prouvé optimal, ou il n'en a pas (« stopped before its search »).
    pub stopped: bool,
    pub trace: Trace,
}

/// Contrainte de kill : de quoi simuler les équipes **vérifiées**, celles dont le donjon a au
/// moins une `[[team.wave]]` avec des tours.
pub struct KillCheck<'a> {
    pub skills: &'a Skills,
    /// Une entrée par équipe de `Config::teams` (même index que `ResolvedMonster::team`) ;
    /// `None` pour une équipe non vérifiée.
    pub teams: Vec<Option<Verified<'a>>>,
}

/// Une équipe vérifiée : son plan, son étage et ses membres dans l'ordre du plan.
pub struct Verified<'a> {
    pub plan: CombatPlan,
    pub floor: &'a Floor,
    /// Noms écrits dans `TeamEntry::members`.
    pub names: Vec<String>,
    /// `unit_id` des membres, même ordre.
    pub members: Vec<u64>,
    /// CR que le lead donne à chaque membre, même ordre.
    pub lead_cr: Vec<f64>,
}

impl Verified<'_> {
    /// Le membre n° `position` tel que le plan le voit.
    fn member(&self, position: usize) -> Member<'_> {
        Member {
            name: self.names.get(position).map_or("?", String::as_str),
            position,
            lead_cr: self.lead_cr.get(position).copied().unwrap_or(0.0),
        }
    }
}

impl<'a> KillCheck<'a> {
    /// Les équipes vérifiées de `raw` (résolu en `config`) : un donjon connu de `dungeons` et au
    /// moins une vague avec des tours.
    pub fn new(
        raw: &CriteriaFile,
        config: &Config,
        bestiary: &Bestiary,
        skills: &'a Skills,
        dungeons: &'a Dungeons,
    ) -> Result<Self, String> {
        let mut teams = Vec::with_capacity(config.teams.len());
        for team in &config.teams {
            let entry = raw.teams.iter().find(|e| e.name == team.name);
            let floor = entry.and_then(|e| e.dungeon.as_deref().and_then(|n| dungeons.floor(n)));
            let (Some(entry), Some(floor)) = (entry, floor) else {
                teams.push(None);
                continue;
            };
            if !entry.has_turns() {
                teams.push(None);
                continue;
            }
            let plan = combat::plan(entry, Some(floor), &entry.members)?;
            let (_, members, lead_cr) = combat::team_members(config, entry, bestiary)?;
            teams.push(Some(Verified {
                plan,
                floor,
                names: entry.members.clone(),
                members: members.iter().map(|t| t.monster.unit_id).collect(),
                lead_cr,
            }));
        }
        Ok(KillCheck { skills, teams })
    }

    fn team(&self, ti: Option<usize>) -> Option<&Verified<'a>> {
        self.teams.get(ti?)?.as_ref()
    }
}

/// Ce que la simulation d'une équipe reproche à ses builds.
#[derive(Debug, Clone)]
struct Verdict {
    /// Vague ratée, à partir de 1.
    wave: usize,
    failure: Failure,
    /// Positions (dans l'équipe) des membres dont le build peut changer l'issue ; vide si aucun
    /// build n'y peut rien (erreur de séquence).
    blame: Vec<usize>,
    /// L'échec vaut aussi pour une borne (`combat::simulate_bound` avec des combattants
    /// optimistes) : erreur de séquence, ou objectif en vie dans la première vague calculée,
    /// `one_shot`.
    bound: bool,
}

impl Verdict {
    /// « wave 2: missing 4 210 damage on Kuhn », ou le texte de l'échec.
    fn text(&self) -> String {
        let what = match &self.failure {
            Failure::Missing { remaining } => remaining
                .iter()
                .map(|(name, hp)| format!("missing {} damage on {name}", report::mana(*hp as u64)))
                .collect::<Vec<_>>()
                .join(", "),
            f => f.to_string(),
        };
        format!("wave {}: {what}", self.wave)
    }
}

/// Simule l'équipe `v` avec ces builds (un par membre, dans l'ordre du plan : sa cible et son
/// `Assignment`). `None` si l'étage est nettoyé.
///
/// Les membres en cause (`Verdict::blame`) :
/// - une séquence invalide ou un skill absent (`Invalid`, `NoSkill`) : aucun, ce n'est pas une
///   affaire de builds ;
/// - l'objectif encore en vie (`Missing`), ou un tour ` no_kill` qui tue (`Overkill`), alors
///   que toutes les vagues jouées sont `one_shot` : ceux qui ont fait des dégâts. L'ordre
///   suivait la séquence et aucun ennemi n'a joué : seuls leurs dégâts décident (la vitesse
///   d'un autre ne fait que changer l'ordre, donc échouer autrement) ; personne si aucun n'a
///   frappé ;
/// - sinon (ordre, cut, allié mort…) : tous, la vitesse et la survie de chacun comptent.
fn simulate_team(
    v: &Verified,
    skills: &Skills,
    by_id: &HashMap<u64, &Rune>,
    members: &[(&ResolvedMonster, &Assignment)],
) -> Option<Verdict> {
    let allies: Vec<combat::Fighter> = members
        .iter()
        .enumerate()
        .map(|(position, (t, a))| {
            let runes: Vec<&Rune> = a
                .runes
                .iter()
                .filter_map(|id| by_id.get(id).copied())
                .collect();
            combat::fighter(t, &v.member(position), &runes, &a.criteria, skills)
        })
        .collect();
    let run = combat::simulate(&v.plan, &allies, v.floor, skills);
    judge(&v.plan, &run, allies.len())
}

/// Le verdict d'un déroulé de `n` alliés (voir `simulate_team`).
fn judge(plan: &CombatPlan, run: &Run, n: usize) -> Option<Verdict> {
    let failure = run.failure()?.clone();
    let wave = run.waves.last().map_or(0, |w| w.wave);
    let (blame, bound) = match &failure {
        Failure::Invalid(_) | Failure::NoSkill { .. } => (Vec::new(), true),
        Failure::Missing { .. } if one_shot_only(plan, run) => (dealers(run), first_computed(run)),
        // Le lanceur a trop frappé, ou les autres trop peu avant lui : tous ceux qui frappent.
        Failure::Overkill { .. } if one_shot_only(plan, run) => (dealers(run), false),
        _ => ((0..n).collect(), false),
    };
    Some(Verdict {
        wave,
        failure,
        blame,
        bound,
    })
}

/// La vague ratée de `run` est-elle la première calculée (les vagues d'avant sans séquence) ?
/// Son état d'entrée ne dépend alors d'aucun build : `combat::simulate_bound` y borne le vrai
/// déroulé.
fn first_computed(run: &Run) -> bool {
    let n = run.waves.len().saturating_sub(1);
    run.waves[..n]
        .iter()
        .all(|w| w.status == combat::WaveStatus::NotComputed)
}

/// Toutes les vagues jouées de `run` sont-elles `one_shot` (aucun ennemi n'y frappe) ?
fn one_shot_only(plan: &CombatPlan, run: &Run) -> bool {
    run.waves
        .iter()
        .all(|w| plan.waves.iter().any(|p| p.wave == w.wave && p.one_shot))
}

/// Positions des alliés qui ont fait des dégâts dans `run` (skill ou passif).
fn dealers(run: &Run) -> Vec<usize> {
    let mut out: Vec<usize> = run
        .waves
        .iter()
        .flat_map(|w| &w.turns)
        .filter_map(|t| match t.actor {
            Target::Ally(i) => {
                let passive = t.passive.iter().flat_map(|p| &p.hits);
                let hit = t.hits.iter().chain(passive).any(|h| h.damage > 0);
                hit.then_some(i)
            }
            Target::Enemy(_) => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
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
pub fn build_loadout<'a>(account: &'a Account, build: &Build) -> Loadout<'a> {
    let ids: Vec<u64> = build.artifacts.iter().flatten().copied().collect();
    loadout_of(account, &ids, build.relic)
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

/// Une `Assignment` : l'équipement du build trouvé, sinon celui en place sans les artefacts de
/// `taken` (pris par d'autres), et les critères évalués dessus.
fn assignment(
    account: &Account,
    t: &ResolvedMonster,
    outcome: SearchOutcome,
    runes: Vec<RuneId>,
    c: BuildCriteria,
    taken: &HashSet<u64>,
) -> Assignment {
    let m = &t.monster;
    let loadout = match &outcome {
        SearchOutcome::Found { build, .. } => build_loadout(account, build),
        _ => {
            let mut worn = gear::equipped(account, m.unit_id);
            for slot in &mut worn.artifacts {
                if slot.is_some_and(|a| taken.contains(&a.id)) {
                    *slot = None;
                }
            }
            worn
        }
    };
    Assignment {
        unit_id: m.unit_id,
        name: t.name.clone(),
        team: t.team,
        artifacts: loadout.artifacts.iter().flatten().map(|a| a.id).collect(),
        relic: loadout.relic.map(|r| r.id),
        criteria: search::with_loadout(m, &loadout, &c),
        outcome,
        runes,
        proposals: Vec::new(),
        kill: None,
        stopped: STOP.stopped(),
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
    assignment(
        account,
        t,
        outcome,
        runes,
        t.criteria.clone(),
        &HashSet::new(),
    )
}

/// Répartition du mode de `config`, par couches (ADR 0002) : par priorité, puis `rebalance` en
/// mode équilibré ; enfin les builds proposés (`propose`).
///
/// - la couche physique : les monstres hors équipe et ceux des équipes sans preset. Les runes et
///   artefacts y sont exclusifs, avec donneurs et coût de retrait ;
/// - une couche par équipe en preset : ses membres seuls, avec tout le pool de runes et
///   d'artefacts. L'exclusivité ne vaut qu'entre ses membres.
///
/// Les couches tournent en parallèle. Résultat : la couche physique, puis les équipes en preset
/// dans l'ordre du fichier, chacune dans son ordre de traitement (`solve_priority`).
///
/// Avec `kill`, la contrainte de kill vaut en mode priorité (`solve_priority`) ; dans les deux
/// modes, chaque membre d'une équipe vérifiée reçoit le verdict de la simulation de ses builds
/// retenus (`Assignment::kill`).
pub fn optimize(account: &Account, config: &Config, kill: Option<&KillCheck>) -> Vec<Assignment> {
    let on_team = |t: &ResolvedMonster, ti: usize| t.team == Some(ti);
    let mut layers: Vec<Config> = Vec::new();
    let physical: Vec<usize> = (0..config.teams.len())
        .filter(|&ti| !config.teams[ti].preset)
        .collect();
    let targets: Vec<ResolvedMonster> = config
        .targets
        .iter()
        .filter(|t| t.team.is_none_or(|ti| !config.teams[ti].preset))
        .cloned()
        .collect();
    if !targets.is_empty() {
        layers.push(layer(config, targets, &physical));
    }
    for ti in (0..config.teams.len()).filter(|&ti| config.teams[ti].preset) {
        let targets: Vec<ResolvedMonster> = config
            .targets
            .iter()
            .filter(|t| on_team(t, ti))
            .cloned()
            .collect();
        if !targets.is_empty() {
            layers.push(layer(config, targets, &[ti]));
        }
    }
    // ponytail: `PROGRESS` est global, les couches en parallèle s'y écrasent (voir la dette).
    layers
        .par_iter()
        .map(|c| {
            let mut out = match c.mode {
                Mode::Priority => solve_priority(account, c, kill),
                // ponytail: le mode équilibré ne vérifie pas la contrainte de kill (ni au départ,
                // ni dans ses échanges) : le rapport dit seulement si l'étage est nettoyé.
                Mode::Balanced => rebalance(account, c, solve_priority(account, c, None)),
            };
            if let Some(kill) = kill {
                settle_kill(account, c, kill, &mut out);
            }
            propose(account, c, &mut out);
            out
        })
        .collect::<Vec<_>>()
        .into_iter()
        .flatten()
        .collect()
}

/// `config` réduit à une couche : ses cibles, ses équipes (index de `config.teams`) et leurs
/// speed tunes. `ResolvedMonster::team` garde l'index du `config` d'origine.
fn layer(config: &Config, targets: Vec<ResolvedMonster>, teams: &[usize]) -> Config {
    Config {
        threshold: config.threshold,
        mode: config.mode,
        excluded: config.excluded.clone(),
        targets,
        speed_tunes: config
            .speed_tunes
            .iter()
            .filter(|st| teams.contains(&st.team))
            .cloned()
            .collect(),
        teams: teams.iter().map(|&ti| config.teams[ti].clone()).collect(),
        warnings: Vec::new(),
    }
}

/// Le libellé de progression d'un monstre : précédé du nom de l'équipe quand `config` est la
/// couche d'une équipe en preset.
fn tag(config: &Config, text: &str) -> String {
    match &config.teams[..] {
        [t] if t.preset => format!("{}: {text}", t.name),
        _ => text.to_string(),
    }
}

/// Mode priorité, exact, sur une couche (`optimize`) : les `unit_id` des cibles y sont uniques,
/// et l'exclusivité des runes et artefacts ne vaut qu'entre eux (le pool est celui du compte).
/// Les monstres en `keep` gardent leurs runes, et ceux en
/// `neglect` dont les runes en place passent leurs critères aussi : ils n'apportent que des
/// vitesses fixes. Les autres (les `optimize` par priorité croissante, puis les `neglect`) sont
/// traités un par un : chacun reçoit le premier build, par score décroissant, qui laisse tous les
/// suivants respecter leurs critères, les speed tunes et la simulation de leur équipe (aucun
/// cut, boost décalé compris). Un `neglect` vise le build le plus modeste.
///
/// Recherche en profondeur : un monstre énumère ses builds (`search::Builds`) et, pour chacun,
/// les suivants cherchent les leurs ; le premier jeu complet trouvé est le résultat. Les
/// vitesses sont élaguées d'avance : un build n'est essayé que si sa vitesse de combat laisse
/// une issue sans cut à son équipe, les membres pas encore runés pris entre leur plus petite
/// vitesse et la plus grande qu'ils atteignent seuls. Avant de descendre, un build est rejeté
/// si l'un des suivants n'a plus de build (`Solver::followers_feasible`). Le dernier monstre ne
/// fait qu'un `best_build` par plage de vitesses permises.
///
/// Les artefacts sont exclusifs comme les runes (un ensemble pris à part : les ids ne partagent
/// pas le même espace) ; les reliques ne se prennent jamais. Un monstre fixé (`keep`, `neglect`
/// gardé) prend aussi ses artefacts en place. `Builds` donne chaque jeu de runes une fois, avec
/// son meilleur équipement ; quand il échoue, le niveau cherche ses autres équipements, dans
/// l'ordre des scores, mêlés à l'énumération (`Solver::try_place_from`) : le résultat reste
/// l'optimum exact par priorité.
///
/// Contrainte de kill (`kill`) : une équipe vérifiée (`KillCheck`) dont aucun membre n'est sans
/// build est simulée dès que le dernier de ses membres traités est posé (`Solver::kill_ok`) ;
/// un échec rejette ce build comme la vérification en avance. Si le build de ce dernier n'y
/// est pour rien (`Verdict::blame`), aucun des siens n'y peut rien : la recherche revient
/// directement au dernier membre en cause (`Solver::jump`). Un échec que nul build posé ne
/// peut changer (séquence invalide, skill absent, ou seuls des monstres fixés en cause) cesse
/// de contraindre l'équipe. Le dernier niveau, quand il clôt une équipe vérifiée, énumère ses
/// builds comme les autres. Avant, à chaque niveau d'une équipe vérifiée, une borne
/// (`Solver::bound_ok`) simule l'équipe avec ses membres pas encore posés au mieux, dans
/// l'ordre de sa séquence : si l'objectif de la première vague calculée survit même ainsi, le
/// build (ou tout le niveau) est rejeté sans chercher les suivants. Ce module ne pose pas
/// `Assignment::kill` (`optimize` le fait).
///
/// Repli, quand un monstre n'a aucun build qui laisse une issue : son équipe n'est plus simulée
/// (ni cut, ni boost, ni kill), mais ses speed tunes tiennent encore de bout en bout, à travers
/// les membres pas encore runés (`tune_bounds`), et la recherche reprend. Sans issue encore, il
/// prend son meilleur build dans les vitesses que les speed tunes lui laissent.
///
/// Résultat dans l'ordre de traitement, les `keep` et `neglect` après les `optimize`.
// ponytail: un groupe sans solution complète est parcouru en entier avant le repli, puis une
// seconde fois, équipe relâchée (au dernier repli, le monstre bloqué prend son meilleur build
// sans regarder les suivants) ; la vérification en avance ne voit qu'un suivant à la fois, donc exponentiel si les
// runes manquent à plusieurs ensemble. Une borne de faisabilité par paire de monstres si ça
// arrive. Contrainte de kill : la borne ne coupe que l'objectif en vie dans la première vague
// calculée (voir `combat::simulate_bound` pour ce qui la rend muette) ; un échec plus loin, ou
// d'ordre, de cut ou d'allié mort, que nul build ne corrige se parcourt en entier.
pub fn solve_priority<'a>(
    account: &'a Account,
    config: &'a Config,
    kill: Option<&'a KillCheck<'a>>,
) -> Vec<Assignment> {
    let mut order: Vec<&ResolvedMonster> = config.targets.iter().collect();
    order.sort_by_key(|t| (t.rune_mode != RuneMode::Optimize, t.priority));
    let (artifacts, relics) = gear_pool(account, config);
    let mut s = Solver {
        account,
        artifact_by_id: artifacts.iter().map(|a| (a.id, *a)).collect(),
        artifacts,
        relics,
        by_id: account.runes.iter().map(|r| (r.id, r)).collect(),
        base: pool(account, config),
        taken: HashSet::new(),
        taken_artifacts: HashSet::new(),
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
        banned_artifacts: Vec::new(),
        blamed: Vec::new(),
        skills: kill.map(|k| k.skills),
        kill_teams: Vec::new(),
        pinned: HashMap::new(),
        jump: None,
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
            PROGRESS.begin(tag(config, &format!("{}: any build", t.name)));
            if search::any_build(m, &s.pool(), &s.gear(&s.free_artifacts()), &t.criteria)
                .0
                .is_none()
            {
                alone.insert(
                    m.unit_id,
                    search::best_build_stats(
                        m,
                        &s.pool(),
                        &s.gear(&s.free_artifacts()),
                        &t.criteria,
                    ),
                );
            }
            continue;
        }
        PROGRESS.begin(tag(config, &format!("{}: max speed", t.name)));
        if search::any_build(m, &s.pool(), &s.gear(&s.free_artifacts()), &t.criteria)
            .0
            .is_none()
        {
            alone.insert(
                m.unit_id,
                search::best_build_stats(m, &s.pool(), &s.gear(&s.free_artifacts()), &t.criteria),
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
    // Les équipes vérifiées de la couche : ses membres y sont tous (une couche prend toutes les
    // copies d'une équipe). Un membre sans build (`alone`) : pas de simulation.
    let mut seen: Vec<usize> = Vec::new();
    for ti in config.targets.iter().filter_map(|t| t.team) {
        let Some(v) = kill.and_then(|k| k.team(Some(ti))) else {
            continue;
        };
        if seen.contains(&ti) {
            continue;
        }
        seen.push(ti);
        let targets: Option<Vec<&ResolvedMonster>> = v
            .members
            .iter()
            .map(|&u| {
                config
                    .targets
                    .iter()
                    .find(|t| t.team == Some(ti) && t.monster.unit_id == u)
            })
            .collect();
        let Some(targets) = targets else {
            continue;
        };
        let last = targets
            .iter()
            .filter_map(|t| s.level_of(t.monster.unit_id))
            .max();
        let enforced = !targets
            .iter()
            .any(|t| alone.contains_key(&t.monster.unit_id));
        let optimistic = match (enforced, kill) {
            (true, Some(kill)) => s.optimistic(v, &targets, kill.skills),
            _ => None,
        };
        s.kill_teams.push(KillTeam {
            v,
            targets,
            last,
            enforced,
            memo: HashMap::new(),
            optimistic,
            bounds: HashMap::new(),
        });
    }
    s.pinned = fixed.clone();
    s.labels = s
        .levels
        .iter()
        .enumerate()
        .map(|(k, t)| tag(config, &format!("{} {}/{}", t.name, k + 1, s.levels.len())))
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
    let taken_artifacts: HashSet<u64> =
        by_unit.values().flat_map(|a| a.artifacts.clone()).collect();
    order
        .iter()
        .filter_map(|t| {
            let u = t.monster.unit_id;
            if let Some(a) = by_unit.remove(&u) {
                return Some(a);
            }
            let (outcome, search) = match alone.remove(&u) {
                Some(found) => found,
                // Arrêté avant sa recherche : pas de build, ses runes actuelles encore libres.
                None if STOP.stopped() => (
                    SearchOutcome::NoBuild {
                        reason: STOPPED_REASON.into(),
                    },
                    SearchStats::default(),
                ),
                None => return None,
            };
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
                ..assignment(
                    account,
                    t,
                    outcome,
                    runes,
                    t.criteria.clone(),
                    &taken_artifacts,
                )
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
    /// Artefacts pris qu'il pourrait porter.
    artifacts: Vec<u64>,
    /// Plage de vitesses permises ; `None` hors équipe.
    speeds: Option<(u32, u32)>,
}

/// Une équipe vérifiée dans le solveur.
struct KillTeam<'a> {
    v: &'a Verified<'a>,
    /// Cible de chaque membre, dans l'ordre du plan.
    targets: Vec<&'a ResolvedMonster>,
    /// Niveau du dernier membre traité : sa pose déclenche la simulation. `None` si tous sont
    /// fixés.
    last: Option<usize>,
    /// La simulation contraint-elle encore la recherche ?
    enforced: bool,
    /// (runes, artefacts, relique) de chaque membre → verdict.
    memo: HashMap<Vec<BuildKey>, Option<Verdict>>,
    /// Borne : le combattant optimiste de chaque membre qui a un niveau (`None` pour un membre
    /// fixé) ; `None` si l'un d'eux n'a aucun build.
    optimistic: Option<Vec<Option<combat::Fighter>>>,
    /// Borne : builds des membres posés (`None` : optimiste) → verdict qui vaut pour une borne.
    bounds: HashMap<Vec<Option<BuildKey>>, Option<Verdict>>,
}

/// Un build essayé par `GearAlts` : (runes, artefacts, relique).
type Tried = ([RuneId; 6], [Option<u64>; 2], Option<u64>);

/// Ce qui distingue un build pour la simulation.
type BuildKey = (Vec<RuneId>, Vec<u64>, Option<u64>);

/// Une pièce d'équipement d'un build, à écarter d'un nœud de `GearAlts` : les ids d'artefacts et
/// de reliques ne partagent pas le même espace. Une relique ne s'écarte que pour un membre
/// d'équipe vérifiée (elle n'est jamais prise, seuls ses dégâts comptent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Piece {
    Artifact(u64),
    Relic(u64),
}

/// Les pièces d'un build.
fn pieces(build: &Build) -> Vec<Piece> {
    let artifacts = build
        .artifacts
        .iter()
        .flatten()
        .map(|&id| Piece::Artifact(id));
    artifacts.chain(build.relic.map(Piece::Relic)).collect()
}

/// Mode priorité, au niveau k : les autres équipements des jeux de runes déjà essayés, mêlés par
/// score à l'énumération `Builds` (voir `Solver::try_place_from`).
#[derive(Default)]
struct GearAlts {
    /// (score, build, pièces écartées de son nœud) à essayer.
    queue: Vec<(f64, Build, Vec<Piece>)>,
    /// Nœuds déjà ouverts : (runes, pièces écartées, triées).
    nodes: HashSet<([RuneId; 6], Vec<Piece>)>,
    /// (runes, artefacts, relique) déjà essayés sans issue.
    failed: HashSet<Tried>,
    /// Jeux de runes sondés (`Solver::probe`) : `None` sans issue quel que soit l'équipement,
    /// `Some(score)` d'un build qui en a une (−∞ si la sonde n'a pas pu se faire).
    probed: HashMap<[RuneId; 6], Option<f64>>,
    /// Écartés par la vérification en avance pendant ce niveau.
    banned_runes: HashSet<RuneId>,
    banned_artifacts: HashSet<u64>,
}

impl GearAlts {
    /// Index du build en file au meilleur score.
    fn best(&self) -> Option<usize> {
        (0..self.queue.len()).max_by(|&a, &b| self.queue[a].0.total_cmp(&self.queue[b].0))
    }
}

/// L'état du mode priorité : runes et artefacts pris, vitesses connues, et un niveau par monstre
/// traité.
struct Solver<'a> {
    account: &'a Account,
    /// Artefacts et reliques de toutes les recherches (`gear_pool`).
    artifacts: Vec<&'a Artifact>,
    artifact_by_id: HashMap<u64, &'a Artifact>,
    relics: Vec<&'a Relic>,
    by_id: HashMap<u64, &'a Rune>,
    /// Le pool de départ : il garde son ordre, donc l'ordre d'exploration, au fil des retours
    /// en arrière.
    base: Vec<&'a Rune>,
    taken: HashSet<RuneId>,
    /// Artefacts pris : un ensemble à part, leurs ids ne sont pas ceux des runes.
    taken_artifacts: HashSet<u64>,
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
    /// Vérification en avance, par niveau : le dernier build trouvé et sa vitesse de combat.
    witness: Vec<Option<(Build, u32)>>,
    /// Vérification en avance, par niveau : les états prouvés sans issue.
    dead: Vec<Vec<DeadEnd>>,
    /// Vérification en avance : runes et artefacts à écarter de l'énumération du niveau en cours
    /// (`has_build`).
    banned: Vec<RuneId>,
    banned_artifacts: Vec<u64>,
    /// Vérification en avance : les artefacts du niveau en cours en cause dans le dernier échec
    /// de `has_build`.
    blamed: Vec<u64>,
    /// Contrainte de kill : le cache des skills (`None` : pas de vérification).
    skills: Option<&'a Skills>,
    kill_teams: Vec<KillTeam<'a>>,
    /// Les monstres fixés (`keep`, `neglect` gardé) et leur assignation.
    pinned: HashMap<u64, Assignment>,
    /// Contrainte de kill : (niveau, équipe de `kill_teams`) où revenir sans essayer les builds
    /// des niveaux d'après, qui ne changent rien à l'échec.
    jump: Option<(usize, usize)>,
}

/// Les critères lisent-ils un artefact pour être tenus ? Seuls un minimum de PV, d'ATK ou de DEF
/// (mains d'artefact) et un minimum dérivé (effets) en dépendent : sans eux, un build sans
/// artefact passe aussi bien.
fn needs_artifacts(c: &BuildCriteria) -> bool {
    [Sheet::Hp, Sheet::Atk, Sheet::Def]
        .into_iter()
        .any(|f| c.min[f].is_some())
        || c.derived.min.iter().any(Option::is_some)
}

impl<'a> Solver<'a> {
    /// Le niveau du monstre `unit_id`, s'il en a un.
    fn level_of(&self, unit_id: u64) -> Option<usize> {
        self.levels
            .iter()
            .position(|t| t.monster.unit_id == unit_id)
    }

    /// Le niveau k est-il membre d'une équipe encore vérifiée ? Son équipement compte alors
    /// pour les dégâts de son équipe.
    fn kill_member(&self, k: usize) -> bool {
        let u = self.levels[k].monster.unit_id;
        self.kill_teams
            .iter()
            .any(|kt| kt.enforced && kt.targets.iter().any(|t| t.monster.unit_id == u))
    }

    /// Le niveau k clôt-il une équipe encore vérifiée ?
    fn kill_last(&self, k: usize) -> bool {
        self.kill_teams
            .iter()
            .any(|kt| kt.enforced && kt.last == Some(k))
    }

    /// La simulation de l'équipe vérifiée n° i sur les builds posés et fixés, mémorisée par jeu
    /// de builds. `None` si elle passe, ou si un membre n'a pas de build.
    fn verdict(&mut self, i: usize) -> Option<Verdict> {
        let skills = self.skills?;
        let kt = &self.kill_teams[i];
        let members: Vec<(&ResolvedMonster, &Assignment)> = kt
            .targets
            .iter()
            .map(|&t| {
                let u = t.monster.unit_id;
                let a = match self.level_of(u) {
                    Some(k) => self.chosen[k].as_ref(),
                    None => self.pinned.get(&u),
                };
                Some((t, a?))
            })
            .collect::<Option<_>>()?;
        let key: Vec<BuildKey> = members
            .iter()
            .map(|(_, a)| (a.runes.clone(), a.artifacts.clone(), a.relic))
            .collect();
        if let Some(v) = kt.memo.get(&key) {
            return v.clone();
        }
        let v = simulate_team(kt.v, skills, &self.by_id, &members);
        self.kill_teams[i].memo.insert(key, v.clone());
        v
    }

    /// Contrainte de kill après la pose du niveau k : s'il clôt une équipe vérifiée, ses vagues
    /// passent-elles ? Un échec dont le build du niveau k n'est pas en cause pose `jump` sur le
    /// dernier niveau en cause ; un échec où aucun niveau n'est en cause (séquence invalide,
    /// seuls des monstres fixés) cesse de contraindre l'équipe, qui passe.
    fn kill_ok(&mut self, k: usize) -> bool {
        let Some(i) = self
            .kill_teams
            .iter()
            .position(|kt| kt.enforced && kt.last == Some(k))
        else {
            return true;
        };
        let Some(v) = self.verdict(i) else {
            return true;
        };
        self.decide(i, k, &v)
    }

    /// Ce que l'échec `v` de l'équipe vérifiée n° i dit du niveau k : `false` s'il rejette le
    /// build posé au niveau k (ou, non posé, tout build), avec `jump` sur le dernier niveau
    /// posé en cause s'il est plus haut ; `true` si aucun niveau posé n'est en cause : l'échec
    /// ne dépend que des monstres fixés et des membres pris au mieux, l'équipe cesse de
    /// contraindre.
    fn decide(&mut self, i: usize, k: usize, v: &Verdict) -> bool {
        let levels: Vec<usize> = v
            .blame
            .iter()
            .filter_map(|&p| self.level_of(self.kill_teams[i].targets[p].monster.unit_id))
            .filter(|&l| self.chosen[l].is_some())
            .collect();
        if levels.contains(&k) {
            return false;
        }
        match levels.into_iter().max() {
            Some(t) => {
                self.jump = Some((t, i));
                false
            }
            None => {
                self.kill_teams[i].enforced = false;
                true
            }
        }
    }

    /// Borne de la contrainte de kill au niveau k (posé ou non) : l'équipe vérifiée de k, ses
    /// membres posés ou fixés avec leurs builds, les autres au mieux (`optimistic`), jouée par
    /// `combat::simulate_bound` (ordre de la séquence, CD 222 et 223 en entier, tours ` no_kill`
    /// qui laissent 1 PV). Si l'objectif de la première vague calculée survit même ainsi
    /// (`Verdict::bound`), aucune suite ne la fait passer : `decide`. Mémorisée par builds
    /// posés.
    fn bound_ok(&mut self, k: usize) -> bool {
        let u = self.levels[k].monster.unit_id;
        let Some(i) = self
            .kill_teams
            .iter()
            .position(|kt| kt.enforced && kt.targets.iter().any(|t| t.monster.unit_id == u))
        else {
            return true;
        };
        let Some(skills) = self.skills else {
            return true;
        };
        let kt = &self.kill_teams[i];
        let Some(optimistic) = &kt.optimistic else {
            return true;
        };
        let mut key: Vec<Option<BuildKey>> = Vec::with_capacity(kt.targets.len());
        let mut allies: Vec<combat::Fighter> = Vec::with_capacity(kt.targets.len());
        for (position, &t) in kt.targets.iter().enumerate() {
            let u = t.monster.unit_id;
            let placed = match self.level_of(u) {
                Some(l) => self.chosen[l].as_ref(),
                None => self.pinned.get(&u),
            };
            match (placed, &optimistic[position]) {
                (Some(a), _) => {
                    key.push(Some((a.runes.clone(), a.artifacts.clone(), a.relic)));
                    let runes: Vec<&Rune> = a
                        .runes
                        .iter()
                        .filter_map(|id| self.by_id.get(id).copied())
                        .collect();
                    let member = kt.v.member(position);
                    allies.push(combat::fighter(t, &member, &runes, &a.criteria, skills));
                }
                (None, Some(f)) => {
                    key.push(None);
                    allies.push(f.clone());
                }
                (None, None) => return true,
            }
        }
        let v = match kt.bounds.get(&key) {
            Some(v) => v.clone(),
            None => {
                let run = combat::simulate_bound(&kt.v.plan, &allies, kt.v.floor, skills);
                let v = run
                    .and_then(|run| judge(&kt.v.plan, &run, allies.len()))
                    .filter(|v| v.bound);
                self.kill_teams[i].bounds.insert(key, v.clone());
                v
            }
        };
        match v {
            Some(v) => self.decide(i, k, &v),
            None => true,
        }
    }

    /// Les combattants optimistes des membres de l'équipe `v` qui ont un niveau : chaque stat
    /// (PV, ATK, DEF, SPD, CR, CD) à son maximum sur tout le pool de runes et d'équipement, aux
    /// critères du membre sans ses minimums ni maximums (une recherche par stat) ; effets
    /// d'artefacts au maximum par slot, propriété de relique au maximum des reliques sur ces
    /// stats. Aucun build réel ne fait mieux sur une seule de ces valeurs. `None` si un membre
    /// n'a aucun build.
    // ponytail: la borne ne coupe que la première vague calculée (une vague nettoyée plus vite
    // laisse d'autres cooldowns à la suivante). Elle suppose chaque formule de skill croissante
    // en ATK, PV, DEF et SPD du lanceur et décroissante en DEF de la cible (vrai des formules
    // connues, pas vérifié une à une), et qu'un kill plus tôt au tour du porteur d'un passif
    // remis à zéro par un kill (Tempest) ne lui coûte aucun dégât sur l'objectif : en vrai, un
    // déclenchement plus tard pourrait profiter d'un DEF↓ posé entre-temps.
    fn optimistic(
        &self,
        v: &Verified,
        targets: &[&'a ResolvedMonster],
        skills: &Skills,
    ) -> Option<Vec<Option<combat::Fighter>>> {
        let gear = self.gear(&self.artifacts);
        let mut out = Vec::with_capacity(targets.len());
        for (position, &t) in targets.iter().enumerate() {
            if self.level_of(t.monster.unit_id).is_none() {
                out.push(None);
                continue;
            }
            let m = &t.monster;
            let mut sheet: Stats = [0.0; 8];
            for f in [
                Sheet::Hp,
                Sheet::Atk,
                Sheet::Def,
                Sheet::Spd,
                Sheet::Cr,
                Sheet::Cd,
            ] {
                let mut c = t.criteria.clone();
                c.weights = [0.0; 8];
                c.weights[f] = 1.0;
                c.score_cap = [None; 8];
                c.min = [None; 8];
                c.max = [None; 8];
                c.derived.min = [None; 3];
                c.derived.weights = [0.0; 3];
                c.gear.named.clear();
                c.gear.dmg = None;
                PROGRESS.begin(format!("{}: best {:?} for the kill bound", t.name, f));
                let SearchOutcome::Found { build, .. } =
                    search::best_build(m, &self.base, &gear, &c)
                else {
                    return None;
                };
                let runes: Vec<&Rune> = build.runes.iter().map(|id| self.by_id[id]).collect();
                let loadout = build_loadout(self.account, &build);
                sheet[f] = stats::sheet_with_gear(m, &runes, &loadout)[f];
            }
            let c = &t.criteria;
            let fits: Vec<&Artifact> = self
                .artifacts
                .iter()
                .copied()
                .filter(|a| search::artifact_fits(m, c, a))
                .collect();
            let best_of = |slot: u8| {
                fits.iter()
                    .filter(|a| a.slot == slot)
                    .fold(DmgMods::default(), |acc, a| {
                        acc.max(&DmgMods::of(&Loadout {
                            artifacts: [Some(*a), None],
                            relic: None,
                        }))
                    })
            };
            let mods = best_of(1).plus(&best_of(2));
            let relics: Vec<RelicProperty> =
                self.relics.iter().map(|r| RelicProperty::of(r)).collect();
            let relic = |read: &Stats| {
                relics
                    .iter()
                    .fold(RelicBonus::default(), |acc, p| acc.max(&p.bonus(read)))
            };
            let speed = stats::combat_speed(m, &sheet, c.spd_bonus_pct);
            let combat = c.derived.combat_stats_with(m, &sheet, speed, &relic);
            let member = v.member(position);
            out.push(Some(combat::assemble(
                t, &member, &sheet, combat, mods, skills,
            )));
        }
        Some(out)
    }

    /// Les artefacts encore libres.
    fn free_artifacts(&self) -> Vec<&'a Artifact> {
        self.artifacts
            .iter()
            .copied()
            .filter(|a| !self.taken_artifacts.contains(&a.id))
            .collect()
    }

    /// Le pool d'équipement : ces artefacts et toutes les reliques.
    fn gear<'s>(&'s self, artifacts: &'s [&'a Artifact]) -> GearPool<'s> {
        GearPool {
            artifacts,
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

    /// Fixe un monstre sur `a` : ses runes et ses artefacts sortent du pool, sa vitesse compte.
    fn pin(&mut self, m: &Monster, a: &Assignment) {
        self.taken.extend(&a.runes);
        self.taken_artifacts.extend(&a.artifacts);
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
    /// équipe. `None` hors équipe. Une équipe qui n'est plus simulée garde ses speed tunes de
    /// bout en bout, y compris à travers les membres pas encore runés (`tune_bounds`).
    fn allowed_speeds(&mut self, k: usize) -> Option<Vec<u32>> {
        let u = self.levels[k].monster.unit_id;
        let ti = self.team_of(u)?;
        let (lo, hi) = self.ranges[&u];
        if self.teams[ti].enforced {
            return Some((lo..=hi).filter(|&v| self.speed_ok(u, v)).collect());
        }
        let team = &self.teams[ti];
        let me = team.team.members.iter().position(|&m| m == u)?;
        let mut bounds: Vec<(u32, u32)> = team
            .team
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| match self.speeds.get(m) {
                _ if i == me => (lo, hi),
                Some(&v) => (v, v),
                // Sans build : sa vitesse n'est pas connue, il ne fait que relayer les speed
                // tunes.
                None => self.ranges.get(m).copied().unwrap_or((0, ANY_SPEED)),
            })
            .collect();
        if !tune_bounds(&team.tunes, &mut bounds) {
            return Some(Vec::new());
        }
        let (lo, hi) = bounds[me];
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
    /// rétrécir en descendant. Un échec laisse dans `blamed` les artefacts du niveau k en cause.
    fn followers_feasible(&mut self, k: usize) -> bool {
        (k + 1..self.levels.len()).all(|j| self.has_build(j, k))
    }

    /// Le niveau j a-t-il encore un build ? Recherche « existe-t-il », avec dominance. Son
    /// dernier build trouvé, s'il reste libre et dans les vitesses permises, suffit ; un état
    /// déjà prouvé sans issue (moins de runes et d'artefacts pris parmi ceux qu'il pourrait
    /// porter, des vitesses permises plus larges) n'est pas revérifié. Un échec retient le moins
    /// possible du build du niveau k : chaque rune, puis chaque artefact, dont le retour au pool
    /// ne suffit pas à rouvrir le niveau j sort de l'état mémorisé, qui sert alors aux autres
    /// builds du niveau k. Les artefacts du niveau k qui restent en cause vont dans `blamed`.
    fn has_build(&mut self, j: usize, k: usize) -> bool {
        self.blamed.clear();
        let span = match self.allowed_speeds(j) {
            Some(a) => match (a.first(), a.last()) {
                (Some(&lo), Some(&hi)) => Some((lo, hi)),
                _ => return false,
            },
            None => None,
        };
        let inside = |v: u32| span.is_none_or(|(lo, hi)| (lo..=hi).contains(&v));
        if let Some((build, v)) = self.witness[j]
            && inside(v)
            && build.runes.iter().all(|id| !self.taken.contains(id))
            && build
                .artifacts
                .iter()
                .flatten()
                .all(|id| !self.taken_artifacts.contains(id))
        {
            return true;
        }
        let wider = |s: Option<(u32, u32)>| match (span, s) {
            (Some((lo, hi)), Some((a, b))) => a <= lo && hi <= b,
            _ => true,
        };
        let worn: Vec<u64> = self.chosen[k]
            .as_ref()
            .map_or(Vec::new(), |a| a.artifacts.clone());
        if let Some(d) = self.dead[j].iter().find(|d| {
            wider(d.speeds)
                && d.taken.iter().all(|id| self.taken.contains(id))
                && d.artifacts
                    .iter()
                    .all(|id| self.taken_artifacts.contains(id))
        }) {
            self.blamed = d
                .artifacts
                .iter()
                .copied()
                .filter(|id| worn.contains(id))
                .collect();
            return false;
        }
        let mut c = self.criteria(j);
        if let Some((lo, hi)) = span {
            config::tighten_min(&mut c, lo as f64);
            config::tighten_max(&mut c, hi as f64);
        }
        let t = self.levels[j];
        let m = &t.monster;
        let found = self.any_build(j, &c);
        if let Some(build) = found {
            let v = self.speed(m, &build.runes, &c) as u32;
            self.witness[j] = Some((build, v));
            return true;
        }
        let mine: Vec<RuneId> = self.chosen[k].as_ref().map_or(Vec::new(), |a| {
            a.runes
                .iter()
                .copied()
                .filter(|id| self.by_id.get(id).is_some_and(|r| fits_main_stats(&c, r)))
                .collect()
        });
        let mine_artifacts: Vec<u64> = worn
            .iter()
            .copied()
            .filter(|id| self.fits(m, &c, *id))
            .collect();
        let mut freed = Vec::new();
        for &id in &mine {
            self.taken.remove(&id);
            if self.any_build(j, &c).is_some() {
                self.taken.insert(id);
            } else {
                freed.push(id);
            }
        }
        let mut freed_artifacts = Vec::new();
        for &id in &mine_artifacts {
            self.taken_artifacts.remove(&id);
            if self.any_build(j, &c).is_some() {
                self.taken_artifacts.insert(id);
            } else {
                freed_artifacts.push(id);
            }
        }
        let cause: Vec<RuneId> = mine
            .iter()
            .copied()
            .filter(|id| !freed.contains(id))
            .collect();
        self.blamed = mine_artifacts
            .iter()
            .copied()
            .filter(|id| !freed_artifacts.contains(id))
            .collect();
        // Une seule pièce du build en cause (rune ou artefact) : l'état sans les pièces libérées
        // est prouvé sans issue (chaque test les retirait). Sans elle, aucun build du niveau k ne
        // laisse d'issue au niveau j si l'état reste sans issue avec les vitesses permises d'avant
        // le niveau k. Elle sort alors de son énumération.
        let mut span = span;
        if cause.len() + self.blamed.len() == 1 {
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
                self.any_build(j, &c).is_none()
            };
            if closed {
                span = before;
                match (cause.first(), self.blamed.first()) {
                    (Some(&x), _) => self.banned.push(x),
                    (None, Some(&x)) => self.banned_artifacts.push(x),
                    (None, None) => {}
                }
            }
        }
        let ids = self
            .taken
            .iter()
            .copied()
            .filter(|id| self.by_id.get(id).is_some_and(|r| fits_main_stats(&c, r)))
            .collect();
        let artifacts = self
            .taken_artifacts
            .iter()
            .copied()
            .filter(|id| self.fits(m, &c, *id))
            .collect();
        self.taken.extend(freed);
        self.taken_artifacts.extend(freed_artifacts);
        self.dead[j].push(DeadEnd {
            taken: ids,
            artifacts,
            speeds: span,
        });
        false
    }

    /// L'artefact `id` peut-il aller à `m` ?
    fn fits(&self, m: &Monster, c: &BuildCriteria, id: u64) -> bool {
        self.artifact_by_id
            .get(&id)
            .is_some_and(|a| search::artifact_fits(m, c, a))
    }

    /// `search::any_build` du niveau j sur le pool restant, compteurs dans sa trace.
    fn any_build(&mut self, j: usize, c: &BuildCriteria) -> Option<Build> {
        let m = &self.levels[j].monster;
        let free = self.free_artifacts();
        let (found, stats) = search::any_build(m, &self.pool(), &self.gear(&free), c);
        self.traces[j].search.add(stats);
        found
    }

    /// Pose un résultat au niveau k : ses runes et ses artefacts sortent du pool, sa vitesse
    /// compte.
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
        let a = assignment(self.account, t, outcome, runes, c, &self.taken_artifacts);
        self.taken_artifacts.extend(&a.artifacts);
        self.chosen[k] = Some(a);
    }

    /// Repli du niveau k : son équipe n'est plus simulée (cut, boosts, kill), seuls ses speed
    /// tunes contraignent encore. `false` si rien ne la contraignait plus déjà.
    fn relax(&mut self, k: usize) -> bool {
        let u = self.levels[k].monster.unit_id;
        let mut changed = false;
        if let Some(ti) = self.team_of(u) {
            changed |= std::mem::take(&mut self.teams[ti].enforced);
        }
        for kt in &mut self.kill_teams {
            if kt.targets.iter().any(|t| t.monster.unit_id == u) {
                changed |= std::mem::take(&mut kt.enforced);
            }
        }
        changed
    }

    fn unplace(&mut self, k: usize) {
        if let Some(a) = self.chosen[k].take() {
            for id in &a.runes {
                self.taken.remove(id);
            }
            for id in &a.artifacts {
                self.taken_artifacts.remove(id);
            }
            self.speeds.remove(&a.unit_id);
        }
    }

    /// Retire les niveaux k et suivants.
    fn unplace_from(&mut self, k: usize) {
        for i in (k..self.levels.len()).rev() {
            self.unplace(i);
        }
    }

    /// Les niveaux k et suivants, avec le repli décrit dans `solve_priority` : l'équipe du
    /// monstre bloqué n'est plus simulée (ni cut ni kill), ses speed tunes tiennent encore, et
    /// la recherche reprend ainsi ; sans issue encore, il prend son meilleur build.
    fn place_from(&mut self, k: usize) {
        if k == self.levels.len() {
            return;
        }
        let mut relaxed = false;
        loop {
            if self.try_place_from(k) {
                return;
            }
            // Une équipe vérifiée qui échoue par des niveaux déjà posés pour de bon (repli) : plus
            // rien n'y change, elle cesse de contraindre et le niveau k réessaie.
            // Sinon, repli : son équipe relâchée, la recherche reprend une fois.
            match self.jump.take() {
                Some((t, i)) if t < k => self.kill_teams[i].enforced = false,
                _ if !relaxed => {
                    relaxed = true;
                    if !self.relax(k) {
                        break;
                    }
                }
                _ => break,
            }
        }
        let m = &self.levels[k].monster;
        let allowed = self.allowed_speeds(k);
        let mut c = self.criteria(k);
        if let Some(a) = &allowed {
            // Bornes croisées si les speed tunes se contredisent : `Impossible`.
            let (lo, hi) = self.ranges[&m.unit_id];
            config::tighten_min(&mut c, a.first().map_or(hi + 1, |&v| v) as f64);
            config::tighten_max(&mut c, a.last().map_or(lo.saturating_sub(1), |&v| v) as f64);
        }
        self.progress(k, 1);
        let free = self.free_artifacts();
        let (outcome, stats) = search::best_build_stats(m, &self.pool(), &self.gear(&free), &c);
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
    ///
    /// Le niveau k essaie ses builds par score décroissant : les jeux de runes de `Builds`, chacun
    /// avec son meilleur équipement, mêlés aux autres équipements des jeux déjà essayés
    /// (`GearAlts`). Un build qui échoue n'ouvre d'autres équipements de son jeu de runes que si
    /// ses artefacts y sont pour quelque chose : seuls comptent les artefacts disputés
    /// (`contested`), qu'un suivant qui en a besoin pourrait porter. L'échec d'un build dit
    /// quels artefacts tout autre équipement du même jeu doit éviter pour avoir une chance (ceux
    /// en cause dans la vérification en avance, sinon tous ses artefacts disputés) : un nœud
    /// (runes, artefacts écartés) ouvre un nœud par artefact à éviter, et chaque nœud donne son
    /// meilleur build (`best_gear`), dans l'ordre des scores. Au premier échec d'un jeu, une
    /// sonde (`probe`) essaie son meilleur build sans aucun artefact disputé : s'il échoue,
    /// aucun équipement du jeu ne réussit ; s'il réussit, seuls les nœuds au-dessus de son score
    /// restent utiles.
    ///
    /// Membre d'une équipe vérifiée, ses artefacts et sa relique comptent pour les dégâts : tous
    /// sont disputés, et la sonde ne prouve rien (sans eux, l'équipe frappe moins fort).
    fn try_place_from(&mut self, k: usize) -> bool {
        let Some(&t) = self.levels.get(k) else {
            return true;
        };
        // Arrêté : les niveaux k et suivants restent sans build, et ce qui est posé reste posé
        // (`solve_priority` leur donne « stopped before its search »).
        if STOP.stopped() {
            return true;
        }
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
        // Contrainte de kill : sans issue même avec ce niveau et les suivants au mieux, aucun de
        // ses builds n'y change rien.
        if !self.bound_ok(k) {
            return false;
        }
        let pool = self.pool();
        let free = self.free_artifacts();

        if k + 1 == self.levels.len() && !self.kill_last(k) {
            // Personne après lui : son meilleur build sur chaque plage de vitesses permises. S'il
            // clôt une équipe vérifiée, il énumère comme les autres jusqu'à ce qu'elle passe.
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
                let (outcome, stats) = search::best_build_stats(m, &pool, &self.gear(&free), &c);
                self.traces[k].search.add(stats);
                if let SearchOutcome::Found { build, score } = outcome
                    && best.is_none_or(|b| score > b.0 + EPS)
                {
                    best = Some((score, build));
                }
            }
            let Some((score, build)) = best else {
                return STOP.stopped();
            };
            self.traces[k].tried += 1;
            let found = SearchOutcome::Found { build, score };
            self.place(k, found, build.runes.to_vec(), c, &allowed);
            return true;
        }

        // ponytail: contrainte de kill, l'équipement passe par la dominance de la recherche, qui ne
        // voit que ce qui compte au score et aux critères : un artefact dont l'apport n'existe
        // qu'au simulateur (CD de première attaque 411, CD sur le slot d'un passif) peut être
        // écarté par un autre, et un jeu qui ne tue qu'avec lui n'est pas trouvé.
        let mut builds = search::Builds::new(m, &pool, &self.gear(&free), &c);
        let contested = self.contested(k, &free, &c);
        let mut alts = GearAlts::default();
        let mut next: Option<(f64, Build)> = None;
        let mut tried = 0;
        // Le meilleur build obtenu et pas encore écarté : posé si l'arrêt tombe avant mieux.
        let mut in_hand: Option<(f64, Build)> = None;
        loop {
            self.progress(k, tried + 1);
            if next.is_none() {
                next = self.next_build(k, &mut builds, &c, &allowed);
            }
            // Le meilleur des deux : l'énumération, ou un autre équipement d'un jeu déjà essayé.
            let (score, build, ban) = match (next, alts.best()) {
                (Some((s, _)), Some(i)) if alts.queue[i].0 > s + EPS => alts.queue.swap_remove(i),
                (Some((s, b)), _) => {
                    next = None;
                    (s, b, Vec::new())
                }
                (None, Some(i)) => alts.queue.swap_remove(i),
                (None, None) => break,
            };
            // Écartés depuis : une rune ferme le jeu, un artefact renvoie à son meilleur
            // équipement sans lui.
            let floor = match alts.probed.get(&build.runes) {
                Some(None) => continue,
                Some(&Some(f)) => f,
                None => f64::NEG_INFINITY,
            };
            if build.runes.iter().any(|id| alts.banned_runes.contains(id)) {
                continue;
            }
            if build
                .artifacts
                .iter()
                .flatten()
                .any(|id| alts.banned_artifacts.contains(id))
            {
                self.push_node(k, &mut alts, build.runes, ban, &c, floor);
                continue;
            }
            let key = (build.runes, build.artifacts, build.relic);
            in_hand = in_hand.or(Some((score, build)));
            let blame = if alts.failed.contains(&key) {
                None
            } else {
                tried += 1;
                match self.attempt(k, build, score, &c, &allowed) {
                    Ok(()) => break,
                    Err(blame) => {
                        // Un échec dû à l'arrêt (vérification en avance) n'écarte pas le build.
                        if !STOP.stopped() {
                            in_hand =
                                in_hand.filter(|h| (h.1.runes, h.1.artifacts, h.1.relic) != key);
                        }
                        if self.jumps_over(k) {
                            break;
                        }
                        alts.failed.insert(key);
                        self.take_bans(&mut builds, &mut alts);
                        blame
                    }
                }
            };
            self.expand(k, &mut alts, &contested, (build, ban, blame), &c, &allowed);
            if self.jumps_over(k) {
                break;
            }
            self.take_bans(&mut builds, &mut alts);
        }
        self.traces[k].search.add(builds.stats);
        // Arrêté en pleine énumération : le meilleur build en main est posé (marqué `stopped`).
        if self.chosen[k].is_none()
            && STOP.stopped()
            && let Some((score, build)) = in_hand
        {
            let found = SearchOutcome::Found { build, score };
            self.place(k, found, build.runes.to_vec(), c, &allowed);
        }
        self.chosen[k].is_some() || STOP.stopped()
    }

    /// Contrainte de kill : un échec plus bas revient-il au-dessus du niveau k (`jump`) ? Arrivé
    /// à son niveau, le saut s'arrête là.
    fn jumps_over(&mut self, k: usize) -> bool {
        match self.jump {
            Some((t, _)) if t < k => true,
            Some(_) => {
                self.jump = None;
                false
            }
            None => false,
        }
    }

    /// Le prochain build de l'énumération dont la vitesse est permise, avec son score.
    fn next_build(
        &mut self,
        k: usize,
        builds: &mut search::Builds,
        c: &BuildCriteria,
        allowed: &Option<Vec<u32>>,
    ) -> Option<(f64, Build)> {
        let m = &self.levels[k].monster;
        loop {
            let build = builds.next()?;
            let speed = self.speed(m, &build.runes, c) as u32;
            if allowed
                .as_ref()
                .is_some_and(|a| a.binary_search(&speed).is_err())
            {
                continue;
            }
            let worn = build.runes.map(|id| self.by_id[&id]);
            let loadout = build_loadout(self.account, &build);
            return Some((search::build_score(m, &worn, &loadout, c), build));
        }
    }

    /// Pose `build` au niveau k, puis cherche les suivants. `Ok` : tout est posé. Sinon rien ne
    /// reste posé à partir de k, et l'erreur dit ce qui a manqué : `Some(artefacts du build en
    /// cause)` si un suivant n'avait plus de build (vérification en avance), `None` si la
    /// simulation de l'équipe qu'il clôt échoue (`kill_ok`) ou si la recherche des suivants a
    /// échoué.
    fn attempt(
        &mut self,
        k: usize,
        build: Build,
        score: f64,
        c: &BuildCriteria,
        allowed: &Option<Vec<u32>>,
    ) -> Result<(), Option<Vec<u64>>> {
        self.traces[k].tried += 1;
        let found = SearchOutcome::Found { build, score };
        self.place(k, found, build.runes.to_vec(), c.clone(), allowed);
        let out = if !self.kill_ok(k) || !self.bound_ok(k) {
            Err(None)
        } else if !self.followers_feasible(k) {
            self.traces[k].rejected += 1;
            Err(Some(std::mem::take(&mut self.blamed)))
        } else if self.try_place_from(k + 1) {
            return Ok(());
        } else {
            Err(None)
        };
        self.unplace(k);
        out
    }

    /// Ce que la vérification en avance a écarté du niveau en cours : les runes sortent de
    /// l'énumération, les artefacts des équipements à venir.
    fn take_bans(&mut self, builds: &mut search::Builds, alts: &mut GearAlts) {
        for id in std::mem::take(&mut self.banned) {
            builds.ban(id);
            alts.banned_runes.insert(id);
        }
        alts.banned_artifacts
            .extend(std::mem::take(&mut self.banned_artifacts));
    }

    /// Les pièces disputées du niveau k : les artefacts libres qu'il peut porter et qu'un suivant
    /// qui a besoin d'artefacts pourrait porter. Les autres ne changent rien à l'issue des
    /// suivants : un suivant sans tel besoin passe aussi bien sans artefact. Un suivant en a
    /// besoin s'il a un minimum de PV, d'ATK, de DEF ou dérivé (`needs_artifacts`), ou s'il est
    /// membre d'une équipe vérifiée (ses dégâts et sa survie en dépendent). Membre d'une équipe
    /// vérifiée, le niveau k dispute tous ses artefacts et toutes les reliques : ils font ses
    /// dégâts.
    fn contested(&self, k: usize, free: &[&Artifact], c: &BuildCriteria) -> HashSet<Piece> {
        let m = &self.levels[k].monster;
        let mine = self.kill_member(k);
        let needy: Vec<(&Monster, BuildCriteria)> = (k + 1..self.levels.len())
            .filter(|&j| self.kill_member(j) || needs_artifacts(&self.criteria(j)))
            .map(|j| (&self.levels[j].monster, self.criteria(j)))
            .collect();
        let artifacts = free
            .iter()
            .filter(|a| search::artifact_fits(m, c, a))
            .filter(|a| mine || needy.iter().any(|(n, cn)| search::artifact_fits(n, cn, a)))
            .map(|a| Piece::Artifact(a.id));
        let relics = self
            .relics
            .iter()
            .filter(|_| mine)
            .map(|r| Piece::Relic(r.id));
        artifacts.chain(relics).collect()
    }

    /// Après l'échec de `build` (son nœud écartait `ban`) : les nœuds de son jeu de runes qui
    /// évitent chacun une des pièces à éviter. Sans pièce disputée à éviter, le jeu est sans
    /// issue quel que soit l'équipement.
    // ponytail: un nœud par pièce à éviter, jusqu'à 2^d pour un jeu dont les artefacts
    // disputés bloquent tour à tour un suivant, chacun une recherche des suivants ; un échec
    // profond accuse tous ses artefacts disputés. Retenir l'artefact en cause si ça ralentit.
    // ponytail: contrainte de kill, les nœuds n'écartent que des pièces : un équipement qui
    // ajoute une pièce à un équipement raté sans le dépasser en score (un artefact de valeur
    // nulle à la place de « aucun ») n'est jamais essayé, même s'il ferait tuer.
    fn expand(
        &mut self,
        k: usize,
        alts: &mut GearAlts,
        contested: &HashSet<Piece>,
        (build, ban, blame): (Build, Vec<Piece>, Option<Vec<u64>>),
        c: &BuildCriteria,
        allowed: &Option<Vec<u32>>,
    ) {
        let runes = build.runes;
        let avoid: Vec<Piece> = match blame {
            Some(ids) => ids.into_iter().map(Piece::Artifact).collect(),
            None => pieces(&build),
        };
        let avoid: Vec<Piece> = avoid
            .into_iter()
            .filter(|p| contested.contains(p))
            .collect();
        if avoid.is_empty() {
            alts.probed.insert(runes, None);
            return;
        }
        let floor = match alts.probed.get(&runes) {
            Some(None) => return,
            Some(&Some(f)) => f,
            None => {
                let f = self.probe(k, alts, contested, runes, c, allowed);
                alts.probed.insert(runes, f);
                match f {
                    None => return,
                    Some(f) => f,
                }
            }
        };
        for a in avoid {
            let mut node = ban.clone();
            node.push(a);
            node.sort();
            node.dedup();
            if alts.nodes.insert((runes, node.clone())) {
                self.push_node(k, alts, runes, node, c, floor);
            }
        }
    }

    /// Sonde un jeu de runes : son meilleur build sans aucun artefact disputé, le plus libre de
    /// ses équipements. Sans issue : aucun équipement du jeu n'en a (`None`). Avec : son score,
    /// et il passe en file. −∞ si le jeu n'a aucun build sans artefact disputé (rien à sonder).
    fn probe(
        &mut self,
        k: usize,
        alts: &mut GearAlts,
        contested: &HashSet<Piece>,
        runes: [RuneId; 6],
        c: &BuildCriteria,
        allowed: &Option<Vec<u32>>,
    ) -> Option<f64> {
        // Ses dégâts dépendent de son équipement : sans pièce disputée, rien n'est prouvé.
        if self.kill_member(k) {
            return Some(f64::NEG_INFINITY);
        }
        let mut all: Vec<Piece> = contested.iter().copied().collect();
        all.sort();
        let mut ban = all.clone();
        ban.extend(alts.banned_artifacts.iter().map(|&id| Piece::Artifact(id)));
        let Some((score, build)) = self.best_gear(k, runes, &ban, c) else {
            return Some(f64::NEG_INFINITY);
        };
        let key = (runes, build.artifacts, build.relic);
        if alts.failed.contains(&key) {
            return None;
        }
        match self.attempt(k, build, score, c, allowed) {
            Ok(()) => {
                self.unplace_from(k);
                alts.queue.push((score, build, all));
                Some(score)
            }
            // Ce qu'elle a écarté passe à l'énumération après `expand` (`take_bans`).
            Err(_) => {
                alts.failed.insert(key);
                None
            }
        }
    }

    /// Met en file le meilleur build du nœud (runes, pièces écartées `ban`), s'il dépasse
    /// `floor`.
    fn push_node(
        &mut self,
        k: usize,
        alts: &mut GearAlts,
        runes: [RuneId; 6],
        ban: Vec<Piece>,
        c: &BuildCriteria,
        floor: f64,
    ) {
        let mut all = ban.clone();
        all.extend(alts.banned_artifacts.iter().map(|&id| Piece::Artifact(id)));
        if let Some((score, build)) = self.best_gear(k, runes, &all, c)
            && score > floor + EPS
        {
            alts.queue.push((score, build, ban));
        }
    }

    /// Le meilleur build du niveau k sur ces 6 runes, sans les pièces `ban` ni les artefacts déjà
    /// pris.
    fn best_gear(
        &mut self,
        k: usize,
        runes: [RuneId; 6],
        ban: &[Piece],
        c: &BuildCriteria,
    ) -> Option<(f64, Build)> {
        let m = &self.levels[k].monster;
        let worn: Vec<&Rune> = runes.iter().map(|id| self.by_id[id]).collect();
        let free: Vec<&Artifact> = self
            .free_artifacts()
            .into_iter()
            .filter(|a| !ban.contains(&Piece::Artifact(a.id)))
            .collect();
        let relics: Vec<&Relic> = self
            .relics
            .iter()
            .copied()
            .filter(|r| !ban.contains(&Piece::Relic(r.id)))
            .collect();
        let gear = GearPool {
            artifacts: &free,
            relics: &relics,
        };
        let (outcome, stats) = search::best_build_stats(m, &worn, &gear, c);
        // Les compteurs seuls : les candidats par slot restent ceux de l'énumération.
        self.traces[k].search.add(SearchStats {
            candidates: Vec::new(),
            gear_candidates: Vec::new(),
            ..stats
        });
        match outcome {
            SearchOutcome::Found { build, score } => Some((score, build)),
            _ => None,
        }
    }
}

/// Complète les vitesses inconnues (`None`) de l'équipe dans `ranges`, speed tunes tenus, jusqu'à
/// une simulation sans cut. `speeds` revient tel quel.
// ponytail: énumération exhaustive du produit des fourchettes des membres pas encore runés (~70^4
// simulations pour une vitesse sans issue à 5 membres) ; élaguer par monotonie ou mémoriser les
// échecs si plusieurs membres restent inconnus.
/// Borne haute de la vitesse d'un membre dont on ne sait rien : aucune vitesse de combat ne
/// l'atteint.
const ANY_SPEED: u32 = 1_000;

/// Resserre les plages de vitesse de l'équipe (une par membre) par ses speed tunes (rapide,
/// lent, écart), jusqu'au point fixe ; `false` si une plage se vide. Exact : au point fixe,
/// chacun à la plus petite vitesse de sa plage tient tous les speed tunes.
fn tune_bounds(tunes: &[(usize, usize, u32)], bounds: &mut [(u32, u32)]) -> bool {
    loop {
        let mut changed = false;
        for &(f, s, gap) in tunes {
            let lo = bounds[s].0 + gap;
            if lo > bounds[f].0 {
                bounds[f].0 = lo;
                changed = true;
            }
            // Max du rapide sous l'écart : le min du rapide passera au-dessus de son max.
            let hi = bounds[f].1.saturating_sub(gap);
            if hi < bounds[s].1 {
                bounds[s].1 = hi;
                changed = true;
            }
        }
        if bounds.iter().any(|&(lo, hi)| lo > hi) {
            return false;
        }
        if !changed {
            return true;
        }
    }
}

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

/// Contrainte de kill, au rapport : chaque équipe vérifiée de `config` est simulée sur les builds
/// de `out`, et le verdict va dans `Assignment::kill` de chacun de ses membres (« not
/// simulated » si un membre n'a pas de build).
pub fn settle_kill(account: &Account, config: &Config, kill: &KillCheck, out: &mut [Assignment]) {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let mut teams: Vec<usize> = config.targets.iter().filter_map(|t| t.team).collect();
    teams.sort();
    teams.dedup();
    for ti in teams {
        let Some(v) = kill.team(Some(ti)) else {
            continue;
        };
        let find = |u: u64| {
            out.iter()
                .position(|a| a.unit_id == u && a.team == Some(ti))
        };
        let at: Vec<Option<usize>> = v.members.iter().map(|&u| find(u)).collect();
        let text = match at
            .iter()
            .position(|i| i.is_none_or(|i| !matches!(out[i].outcome, SearchOutcome::Found { .. })))
        {
            Some(p) => Some(format!(
                "not simulated: {} has no build",
                v.names.get(p).map_or("?", |n| n.trim())
            )),
            None => {
                let members: Option<Vec<(&ResolvedMonster, &Assignment)>> = at
                    .iter()
                    .flatten()
                    .map(|&i| {
                        let a = &out[i];
                        let t = config
                            .targets
                            .iter()
                            .find(|t| t.team == Some(ti) && t.monster.unit_id == a.unit_id)?;
                        Some((t, a))
                    })
                    .collect();
                members.and_then(|m| simulate_team(v, kill.skills, &by_id, &m).map(|v| v.text()))
            }
        };
        for i in at.into_iter().flatten() {
            out[i].kill = text.clone();
        }
    }
}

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
    PROGRESS.begin(tag(config, "Balanced mode"));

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
    // Arrêté : les scores seuls sont ceux de recherches interrompues, rien à échanger.
    if STOP.stopped() {
        PROGRESS.begin("");
        return out;
    }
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
        if STOP.stopped() {
            break;
        }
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
            ..assignment(account, t, found, runes.to_vec(), c, &HashSet::new())
        };
    }
    PROGRESS.begin("");
    out
}

/// Les builds proposés de chaque monstre qui en demande plus d'un (`ResolvedMonster::proposals`),
/// hors `keep` et hors monstre sans build : le build affecté, puis, sur le pool qui lui reste
/// (ses runes et artefacts, et ce que les autres n'ont pas pris), les meilleurs builds dont la
/// paire d'artefacts diffère de toutes les précédentes. La proposition n est le meilleur build
/// qui écarte au moins un artefact de chaque paire déjà sortie : une recherche par choix d'un
/// artefact dans chaque paire (au plus 2^(n−1), sans les choix qui en contiennent un autre),
/// aux critères de son build. Les autres gardent leurs builds : une proposition tient, contre
/// leurs vitesses finales, les speed tunes et les équipes sans cut que tient le build affecté
/// (`proposal_speeds`) ; chaque recherche se fait par plage contiguë de vitesses permises, le
/// meilleur build de toutes les plages l'emporte.
///
/// Une paire n'est que ses artefacts : un slot « aucun » n'est rien à écarter. Une paire sans
/// aucun artefact arrête donc les propositions (toute autre en ajouterait un sans en libérer
/// aucun) ; de même, une paire qui garde un artefact d'une précédente en ajoutant l'autre slot
/// n'est jamais proposée.
// ponytail: les propositions ne sont pas simulées : une proposition peut faire échouer la
// contrainte de kill de son équipe, même quand le build affecté la tient.
pub fn propose(account: &Account, config: &Config, out: &mut [Assignment]) {
    let base = pool(account, config);
    let (artifacts, relics) = gear_pool(account, config);
    for i in 0..out.len() {
        // Arrêté : pas de proposition (une recherche interrompue ne rendrait pas la meilleure).
        if STOP.stopped() {
            break;
        }
        let Some(t) = config
            .targets
            .iter()
            .find(|t| t.monster.unit_id == out[i].unit_id)
        else {
            continue;
        };
        let SearchOutcome::Found { build, .. } = out[i].outcome else {
            continue;
        };
        if t.proposals <= 1 || t.rune_mode == RuneMode::Keep {
            continue;
        }
        let others = || out.iter().enumerate().filter(move |(j, _)| *j != i);
        let taken: HashSet<RuneId> = others().flat_map(|(_, a)| a.runes.clone()).collect();
        let taken_artifacts: HashSet<u64> =
            others().flat_map(|(_, a)| a.artifacts.clone()).collect();
        let runes: Vec<&Rune> = base
            .iter()
            .copied()
            .filter(|r| !taken.contains(&r.id))
            .collect();
        let spans = match proposal_speeds(account, config, out, i, &runes) {
            Some(a) => contiguous_ranges(&a).into_iter().map(Some).collect(),
            None => vec![None],
        };
        let mut list = vec![build];
        while list.len() < t.proposals {
            PROGRESS.begin(tag(
                config,
                &format!("{}: proposal {}", t.name, list.len() + 1),
            ));
            let Some(bans) = hitting_sets(&list) else {
                break;
            };
            let mut best: Option<(f64, Build)> = None;
            for ban in bans {
                let free: Vec<&Artifact> = artifacts
                    .iter()
                    .copied()
                    .filter(|a| !taken_artifacts.contains(&a.id) && !ban.contains(&a.id))
                    .collect();
                let gear = GearPool {
                    artifacts: &free,
                    relics: &relics,
                };
                for span in &spans {
                    let mut c = out[i].criteria.clone();
                    if let Some((lo, hi)) = *span {
                        config::tighten_min(&mut c, lo as f64);
                        config::tighten_max(&mut c, hi as f64);
                    }
                    if let SearchOutcome::Found { build, score } =
                        search::best_build(&t.monster, &runes, &gear, &c)
                        && best.is_none_or(|b| score > b.0 + EPS)
                    {
                        best = Some((score, build));
                    }
                }
            }
            let Some((_, next)) = best else {
                break;
            };
            list.push(next);
        }
        out[i].proposals = list;
    }
    PROGRESS.begin("");
}

/// Les vitesses de combat permises aux propositions de `out[i]`, triées, contre les vitesses
/// finales des autres : celles qui tiennent chaque speed tune avec un autre monstre et gardent
/// sans cut chaque équipe à ennemis ou à boosts, parmi ces contraintes celles que tient son
/// build affecté (comme `rebalance` : une contrainte déjà cassée ne se revérifie pas). Elles
/// vont de sa vitesse sans runes (ou son minimum) à la plus grande qu'il atteint sur `runes`.
/// `None` sans contrainte.
fn proposal_speeds(
    account: &Account,
    config: &Config,
    out: &[Assignment],
    i: usize,
    runes: &[&Rune],
) -> Option<Vec<u32>> {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let target = |u: u64| config.targets.iter().find(|t| t.monster.unit_id == u);
    let mut speeds: HashMap<u64, u32> = out
        .iter()
        .filter_map(|a| {
            let worn: Vec<&Rune> = a
                .runes
                .iter()
                .filter_map(|id| by_id.get(id).copied())
                .collect();
            let m = &target(a.unit_id)?.monster;
            Some((a.unit_id, combat_speed(m, &worn, &a.criteria) as u32))
        })
        .collect();
    let u = out[i].unit_id;
    let holds = |st: &SpeedTune, s: &HashMap<u64, u32>| match (s.get(&st.faster), s.get(&st.slower))
    {
        (Some(&a), Some(&b)) => a >= b + st.gap as u32,
        _ => true,
    };
    let cut_free = |team: &Team, s: &HashMap<u64, u32>| {
        let v: Option<Vec<u32>> = team.members.iter().map(|m| s.get(m).copied()).collect();
        v.is_none_or(|v| turns::cut_free(team, &v))
    };
    let tunes: Vec<&SpeedTune> = config
        .speed_tunes
        .iter()
        .filter(|st| st.faster == u || st.slower == u)
        .filter(|st| holds(st, &speeds))
        .collect();
    let teams: Vec<&Team> = config
        .teams
        .iter()
        .filter(|t| t.members.contains(&u))
        .filter(|t| !t.enemies.is_empty() || !t.boosts.is_empty())
        .filter(|t| cut_free(t, &speeds))
        .collect();
    if tunes.is_empty() && teams.is_empty() {
        return None;
    }
    let t = target(u)?;
    let m = &t.monster;
    let c = &out[i].criteria;
    // La plus grande vitesse sur ces runes, sans les minimums (une borne, comme le solveur).
    let mut fast = c.clone();
    fast.weights = [0.0; 8];
    fast.weights[Sheet::Spd] = 1.0;
    fast.derived.weights = [0.0; 3];
    fast.min = [None; 8];
    fast.derived.min = [None; 3];
    let hi = match search::best_build(m, runes, &GearPool::default(), &fast) {
        SearchOutcome::Found { build, .. } => {
            let worn: Vec<&Rune> = build.runes.iter().map(|id| by_id[id]).collect();
            combat_speed(m, &worn, c) as u32
        }
        _ => return Some(Vec::new()),
    };
    let floor = stats::combat_speed(m, &m.base, c.spd_bonus_pct);
    let lo = c.min[Sheet::Spd].map_or(floor, |v| stats::ceil_speed(v).max(floor)) as u32;
    Some(
        (lo..=hi)
            .filter(|&v| {
                speeds.insert(u, v);
                tunes.iter().all(|st| holds(st, &speeds))
                    && teams.iter().all(|t| cut_free(t, &speeds))
            })
            .collect(),
    )
}

/// Les ensembles minimaux d'artefacts qui contiennent au moins un artefact de chaque build, ou
/// `None` si un build n'en a aucun.
fn hitting_sets(builds: &[Build]) -> Option<Vec<Vec<u64>>> {
    let mut sets: Vec<Vec<u64>> = vec![Vec::new()];
    for b in builds {
        let pair: Vec<u64> = b.artifacts.iter().flatten().copied().collect();
        if pair.is_empty() {
            return None;
        }
        let mut next: Vec<Vec<u64>> = Vec::new();
        for set in &sets {
            for &a in &pair {
                let mut x = set.clone();
                if !x.contains(&a) {
                    x.push(a);
                    x.sort();
                }
                if !next.contains(&x) {
                    next.push(x);
                }
            }
        }
        // Un ensemble qui en contient un autre n'ouvre aucun build de plus.
        sets = next
            .iter()
            .filter(|x| {
                !next
                    .iter()
                    .any(|y| y != *x && y.iter().all(|a| x.contains(a)))
            })
            .cloned()
            .collect();
    }
    Some(sets)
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
