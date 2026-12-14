//! Recherche exacte du meilleur build d'un monstre : branch & bound, parallélisé avec rayon
//! sur les premiers slots explorés (jusqu'à trois).
//!
//! Tout repose sur l'additivité de `stats` : chaque rune apporte des `Stats` fixes et un score
//! fixe, les bonus de set s'ajoutent sur les feuilles. Les bornes hautes ajoutent le meilleur
//! bonus de set encore possible, donc l'élagage reste exact. Une rune Intangible (au plus une
//! par build) complète le seul set cassé du build, comme en jeu (`stats::intangible_set`).
//!
//! Un build compte jusqu'à 9 niveaux : les 6 slots de rune (les plus étroits d'abord), puis
//! l'artefact d'élément, l'artefact d'archétype et la relique. Chaque niveau d'équipement a un
//! candidat « aucun » ; un niveau qui n'a que lui disparaît. Un artefact apporte sa main (dans
//! la fiche) et une valeur fixe hors fiche : son gain de `DMG` linéarisé et ses poids écrits.
//! La relique apporte sa main ; sa propriété unique dépend de la fiche de la feuille, qui la
//! calcule exactement, et ses bornes la prennent sur le max atteignable de la stat lue.
//!
//! Avant chaque recherche, un filtre de dominance retire, dans un même slot et un même set
//! (Intangible à part), toute rune qu'une rune placée avant elle vaut au moins sur l'objectif,
//! sur chaque stat qui a un minimum et, à l'envers, sur chaque stat qui a un plafond : un build
//! qui utilise la première marche aussi bien avec la seconde. Même règle pour l'équipement, avec
//! en plus les effets d'artefact que lit le terme dérivé et les effets à poids écrit, ou la
//! propriété de la relique (même famille, même stat lue, seuil et bonus au moins aussi bons).
//!
//! Les stats dérivées (`DMG`, `EHP`, `EHP_D`, voir `derived`) ne sont pas additives : leur terme
//! s'ajoute à l'objectif sur la fiche absolue de la feuille, et les bornes le calculent sur le
//! max atteignable de chaque stat, plafonné, avec les effets d'artefacts posés plus le max des
//! niveaux restants, et la meilleure propriété de relique encore possible. Elles croissent avec
//! chacun, donc la borne reste exacte ; ces stats entrent dans le filtre de dominance comme si
//! elles avaient un minimum. Sans critère dérivé, rien de tout cela ne tourne.

use std::collections::{BinaryHeap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::config::element_name;
use crate::derived::{self, DamageUse, Derived, DerivedCriteria};
use crate::export::{Monster, Rune, Stat};
use crate::gear::{
    Artifact, DmgMods, GearEffects, Loadout, Relic, RelicBonus, RelicFamily, RelicProperty,
};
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
    /// Ce que valent artefacts et relique hors de la fiche.
    pub gear: GearCriteria,
}

/// Les critères d'équipement d'un monstre, posés par `config::resolve`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GearCriteria {
    /// Archétype SWARFARM du monstre (1 attaque, 2 défense, 3 PV, 4 support) : celui des
    /// artefacts de son slot 2. `None` : aucun artefact d'archétype.
    pub archetype: Option<u8>,
    /// Poids écrits (`artifact_weights`), en score par point d'effet : (id d'effet, poids d'un
    /// roll max ÷ `gear::max_roll`).
    pub named: Vec<(u16, f64)>,
    /// Le poids `DMG` converti pour les effets d'artefact et le Conquest ; `None` sans poids
    /// `DMG`.
    pub dmg: Option<DmgLinear>,
}

/// Le point où `config::dmg_weights` linéarise un poids `DMG` : le build actuel, équipement en
/// place. Un artefact vaut `scale` × le gain relatif de `DMG` qu'il apporte au build actuel privé
/// de l'artefact de son slot ; un point de DMG% (Conquest), `scale` × son gain relatif sur le
/// build actuel sans relique. Même conversion que les poids de fiche : `scale` = poids `DMG` ÷
/// gain relatif du roll de fiche le plus utile.
#[derive(Debug, Clone, PartialEq)]
pub struct DmgLinear {
    /// Fiche du build actuel, mains d'équipement comprises, et sa vitesse de combat.
    pub sheet: Stats,
    pub speed: f64,
    /// Effets d'artefacts en place.
    pub mods: DmgMods,
    /// Les mêmes sans l'artefact du slot 1, puis sans celui du slot 2.
    pub without: [DmgMods; 2],
    /// Relique en place.
    pub relic: Option<RelicProperty>,
    pub scale: f64,
}

/// Les artefacts et reliques que la recherche peut prendre. Elle ne garde que ceux qui vont au
/// monstre : jamais un intangible, un artefact seulement à un 6★, de son élément (slot 1) ou de
/// son archétype (slot 2).
#[derive(Debug, Clone, Copy, Default)]
pub struct GearPool<'a> {
    pub artifacts: &'a [&'a Artifact],
    pub relics: &'a [&'a Relic],
}

impl<'a> GearPool<'a> {
    /// L'équipement d'un build, retrouvé dans le pool.
    pub fn loadout(&self, build: &Build) -> Loadout<'a> {
        let artifact = |id: Option<u64>| {
            let id = id?;
            self.artifacts.iter().copied().find(|a| a.id == id)
        };
        Loadout {
            artifacts: build.artifacts.map(artifact),
            relic: build
                .relic
                .and_then(|id| self.relics.iter().copied().find(|r| r.id == id)),
        }
    }
}

/// Un build : 6 runes rangées par slot, l'artefact de chaque slot (élément, archétype) et la
/// relique, `None` pour aucun.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Build {
    pub runes: [RuneId; 6],
    pub artifacts: [Option<u64>; 2],
    pub relic: Option<u64>,
}

impl Build {
    /// Les artefacts et la relique d'un équipement, artefacts rangés par slot.
    pub fn with_loadout(runes: [RuneId; 6], loadout: &Loadout) -> Build {
        let mut artifacts = [None; 2];
        for a in loadout.artifacts.iter().flatten() {
            if (1..=2).contains(&a.slot) {
                artifacts[usize::from(a.slot - 1)] = Some(a.id);
            }
        }
        Build {
            runes,
            artifacts,
            relic: loadout.relic.map(|r| r.id),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SearchOutcome {
    /// `score` = `build_score` du build.
    Found { build: Build, score: f64 },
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
    /// Pareil pour l'artefact d'élément, l'artefact d'archétype et la relique, « aucun » compris.
    pub gear_candidates: Vec<(usize, usize)>,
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
            self.gear_candidates = other.gear_candidates;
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

    /// Étape sans score de `total` morceaux (les pages d'un téléchargement), comptés par `step`.
    pub fn begin_count(&self, label: impl Into<String>, total: u64) {
        self.begin(label);
        self.total.store(total, Relaxed);
        self.best.store(NO_SCORE, Relaxed);
    }

    pub fn step(&self) {
        self.done.fetch_add(1, Relaxed);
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
            NO_SCORE => String::new(),
            0 => " · no build".to_string(),
            k => format!(" · best {:.1}", unkey(k)),
        };
        Some(format!("{label} · {pct} % · {} s{best}", elapsed.as_secs()))
    }
}

/// `best` d'une étape sans score (`begin_count`) : la ligne n'en parle pas.
const NO_SCORE: u64 = u64::MAX;

/// L'arrêt du calcul en cours : un drapeau (`request_stop`) et une échéance (`begin_run`), lus
/// dans les boucles chaudes de la recherche (tous les 1024 nœuds par thread, à chaque branche)
/// et entre les étapes du solveur. À l'arrêt, chaque recherche rend son meilleur build trouvé,
/// l'énumération `Builds` ne rend plus rien et le solveur pose ce qu'il a : un monstre pas encore
/// cherché ressort sans build (`STOPPED_REASON`). Un seul drapeau pour toutes les couches.
// ponytail: un seul état global comme `PROGRESS` ; deux calculs en même temps s'arrêtent
// ensemble.
pub struct Stop {
    flag: AtomicBool,
    /// Échéance en nanosecondes depuis `epoch()` ; `u64::MAX` : sans limite.
    deadline: AtomicU64,
    /// Début du calcul, en nanosecondes depuis `epoch()`.
    started: AtomicU64,
    /// Durée écoulée à l'instant où le drapeau est tombé, en nanosecondes ; 0 : pas arrêté.
    stopped_after: AtomicU64,
    /// Pour les tests : le n-ième `stopped()` lève le drapeau ; 0 : inactif.
    countdown: AtomicU64,
}

pub static STOP: Stop = Stop {
    flag: AtomicBool::new(false),
    deadline: AtomicU64::new(u64::MAX),
    started: AtomicU64::new(0),
    stopped_after: AtomicU64::new(0),
    countdown: AtomicU64::new(0),
};

/// La raison d'un monstre qu'on n'a pas eu le temps de chercher.
pub const STOPPED_REASON: &str = "stopped before its search";

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn nanos() -> u64 {
    u64::try_from(epoch().elapsed().as_nanos()).unwrap_or(u64::MAX - 1)
}

impl Stop {
    /// Début d'un calcul : le drapeau retombe, l'échéance est `minutes` plus tard (`None` : sans
    /// limite ; une limite nulle ou négative arrête aussitôt).
    pub fn begin_run(&self, minutes: Option<f64>) {
        let now = nanos();
        self.started.store(now, Relaxed);
        self.stopped_after.store(0, Relaxed);
        self.countdown.store(0, Relaxed);
        let deadline = minutes.map_or(u64::MAX, |m| {
            let ns = (m.max(0.0) * 60e9).min(1e18);
            now.saturating_add(ns as u64)
        });
        self.deadline.store(deadline, Relaxed);
        self.flag.store(false, Relaxed);
    }

    /// Demande l'arrêt : le calcul rend ce qu'il a. Sans effet hors calcul.
    pub fn request_stop(&self) {
        self.trip();
    }

    /// L'arrêt est-il demandé, ou l'échéance passée ? Léger : un chargement atomique, plus
    /// l'horloge si une échéance existe.
    pub fn stopped(&self) -> bool {
        if self.flag.load(Relaxed) {
            return true;
        }
        if self.countdown.load(Relaxed) > 0
            && self
                .countdown
                .try_update(Relaxed, Relaxed, |c| c.checked_sub(1))
                == Ok(1)
        {
            self.trip();
            return true;
        }
        let deadline = self.deadline.load(Relaxed);
        if deadline != u64::MAX && nanos() >= deadline {
            self.trip();
            return true;
        }
        false
    }

    /// Pour les tests : lève le drapeau au `checks`-ième appel de `stopped`, après `begin_run`.
    /// Un arrêt à un endroit précis d'une recherche, sans course contre l'horloge.
    #[doc(hidden)]
    pub fn stop_after_checks(&self, checks: u64) {
        self.countdown.store(checks, Relaxed);
    }

    fn trip(&self) {
        if !self.flag.swap(true, Relaxed) {
            let spent = nanos().saturating_sub(self.started.load(Relaxed));
            self.stopped_after.store(spent.max(1), Relaxed);
        }
    }

    /// Fin du calcul : l'avertissement du rapport s'il a été arrêté, puis le drapeau retombe
    /// (une recherche lancée ensuite hors `begin_run` n'est pas arrêtée).
    pub fn end_run(&self) -> Option<String> {
        self.stopped();
        let spent = self.stopped_after.swap(0, Relaxed);
        self.deadline.store(u64::MAX, Relaxed);
        self.flag.store(false, Relaxed);
        (spent > 0).then(|| {
            let secs = spent as f64 / 1e9;
            let after = if secs < 60.0 {
                format!("{secs:.0} s")
            } else {
                format!("{:.1} min", secs / 60.0)
            };
            format!("run stopped after {after}: not proven optimal")
        })
    }
}

/// Tolérance des comparaisons de stats (sommes de f64 dans des ordres différents).
const EPS: f64 = 1e-9;
const NO_BUILD: &str = "no build meets the sets, the main stats and the maximums";
const J: usize = INTANGIBLE as usize;
/// Niveaux d'un build : 6 runes, 2 artefacts, 1 relique.
const LEVELS: usize = 9;
const RUNE_LEVELS: usize = 6;
/// Le « set » d'un candidat d'équipement : aucun.
const NO_SET: u8 = 255;

/// Ce que les plafonds de score retirent à une fiche : poids positif × dépassement, en rolls.
fn over_cap(m: &Monster, sheet: &Stats, c: &BuildCriteria) -> f64 {
    let excess: Stats =
        std::array::from_fn(|i| c.score_cap[i].map_or(0.0, |cap| (sheet[i] - cap).max(0.0)));
    stats::score_gain(m, &excess, &c.weights.map(|w| w.max(0.0)))
}

/// L'objectif d'une fiche : `stats::score` sur les poids moins ce qui dépasse les plafonds de
/// score, plus `DerivedCriteria::score` sur les stats dérivées à la vitesse de combat de la fiche.
/// La fiche contient les mains de l'équipement `c.derived.gear` (`with_loadout`) ; sans la
/// valeur hors fiche de l'équipement, que `build_score` ajoute.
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

/// La fiche sans runes ni équipement : la base.
fn bare_sheet(m: &Monster) -> Stats {
    stats::sheet_stats(m, &[], None)
}

/// La fiche sans runes, bonus de vitesse compris : les écarts des contraintes en partent.
fn shift_of(m: &Monster, c: &BuildCriteria) -> Stats {
    let mut shift = bare_sheet(m);
    shift[Sheet::Spd] += m.base[Sheet::Spd] * c.spd_bonus_pct / 100.0;
    shift
}

/// `c` évalué sur cet équipement : `DerivedCriteria::gear` prend ses effets.
pub fn with_loadout(m: &Monster, loadout: &Loadout, c: &BuildCriteria) -> BuildCriteria {
    let mut c = c.clone();
    c.derived.gear = GearEffects::of(m, loadout);
    c
}

/// Le score d'un build, l'objectif de la recherche : `objective` de sa fiche (mains comprises,
/// effets de l'équipement dans les stats dérivées), plus la valeur hors fiche de ses artefacts
/// (gain de `DMG` linéarisé, poids écrits) et de la propriété de sa relique (ses % de la base
/// au poids de la stat, son DMG% au poids linéarisé de `DMG`).
pub fn build_score(m: &Monster, runes: &[&Rune], loadout: &Loadout, c: &BuildCriteria) -> f64 {
    let c = with_loadout(m, loadout, c);
    let sheet = stats::sheet_with_gear(m, runes, loadout);
    let gv = GearValue::of(m, &c);
    let artifacts: f64 = loadout
        .artifacts
        .iter()
        .flatten()
        .map(|a| artifact_extra(m, a, &c, &gv))
        .sum();
    let relic = loadout.relic.map_or(0.0, |_| {
        let speed = stats::combat_speed(m, &sheet, c.spd_bonus_pct);
        let bonus = c.derived.combat_stats(m, &sheet, speed).relic;
        let points = relic_points(m, &bonus);
        stats::score_gain(m, &points, &c.weights) + gv.conquest * bonus.dmg_pct
    });
    objective(m, &sheet, &c) + artifacts + relic
}

/// Ce que valent, pour la valeur hors fiche, un artefact sur le build de référence (`DMG` du
/// build actuel privé de l'artefact de chaque slot) et un point de DMG% de relique.
#[derive(Default)]
struct GearValue {
    v0: [f64; 2],
    conquest: f64,
}

impl GearValue {
    fn of(m: &Monster, c: &BuildCriteria) -> GearValue {
        let Some(lin) = &c.gear.dmg else {
            return GearValue::default();
        };
        let dmg = |mods: &DmgMods, relic: &dyn Fn(&Stats) -> RelicBonus| {
            c.derived.values_with(m, &lin.sheet, lin.speed, mods, relic)[0]
        };
        let worn = |read: &Stats| lin.relic.map_or(RelicBonus::default(), |p| p.bonus(read));
        let bare = dmg(&lin.mods, &|_| RelicBonus::default());
        let one = RelicBonus {
            dmg_pct: 1.0,
            ..RelicBonus::default()
        };
        let plus = dmg(&lin.mods, &|_| one);
        GearValue {
            v0: [dmg(&lin.without[0], &worn), dmg(&lin.without[1], &worn)],
            conquest: if bare > 0.0 {
                lin.scale * (plus / bare - 1.0)
            } else {
                0.0
            },
        }
    }
}

/// Les effets de dégâts d'un artefact seul.
fn artifact_mods(a: &Artifact) -> DmgMods {
    DmgMods::of(&Loadout {
        artifacts: [Some(a), None],
        relic: None,
    })
}

/// Σ des valeurs de l'effet `id` d'un artefact.
fn effect_sum(a: &Artifact, id: u16) -> f64 {
    a.effects.iter().filter(|e| e.0 == id).map(|e| e.1).sum()
}

/// Valeur hors fiche d'un artefact : poids écrits, plus son gain de `DMG` linéarisé
/// (`DmgLinear`).
fn artifact_extra(m: &Monster, a: &Artifact, c: &BuildCriteria, gv: &GearValue) -> f64 {
    let named: f64 = c
        .gear
        .named
        .iter()
        .map(|&(id, w)| w * effect_sum(a, id))
        .sum();
    let dmg = match &c.gear.dmg {
        Some(lin) if (1..=2).contains(&a.slot) => {
            let s = usize::from(a.slot - 1);
            if gv.v0[s] > 0.0 {
                let mods = lin.without[s].plus(&artifact_mods(a));
                let worn =
                    |read: &Stats| lin.relic.map_or(RelicBonus::default(), |p| p.bonus(read));
                let v = c
                    .derived
                    .values_with(m, &lin.sheet, lin.speed, &mods, &worn)[0];
                lin.scale * (v / gv.v0[s] - 1.0)
            } else {
                0.0
            }
        }
        _ => 0.0,
    };
    named + dmg
}

/// Les points de fiche d'une main d'équipement.
fn main_points(m: &Monster, main: Option<(Stat, f64)>) -> Stats {
    let mut out = [0.0; 8];
    if let Some((stat, value)) = main {
        let (i, v) = stats::effect_points(m, stat, value);
        out[i] += v;
    }
    out
}

/// Les points de PV, d'ATK et de DEF qu'ajoute une propriété de relique (en % de la base).
fn relic_points(m: &Monster, b: &RelicBonus) -> Stats {
    let mut out = [0.0; 8];
    for (f, pct) in [
        (Sheet::Hp, b.hp_pct),
        (Sheet::Atk, b.atk_pct),
        (Sheet::Def, b.def_pct),
    ] {
        out[f] = m.base[f] * pct / 100.0;
    }
    out
}

/// L'artefact peut-il aller à ce monstre ? Jamais un intangible ; seulement à un 6★, de son
/// élément (slot 1) ou de son archétype (slot 2, `GearCriteria::archetype`).
pub fn artifact_fits(m: &Monster, c: &BuildCriteria, a: &Artifact) -> bool {
    !a.intangible
        && m.stars == 6
        && match a.slot {
            1 => a.element == m.element,
            2 => c.gear.archetype == Some(a.archetype),
            _ => false,
        }
}

pub fn best_build(
    m: &Monster,
    pool: &[&Rune],
    gear: &GearPool,
    criteria: &BuildCriteria,
) -> SearchOutcome {
    best_build_stats(m, pool, gear, criteria).0
}

/// `best_build`, avec ses compteurs.
pub fn best_build_stats(
    m: &Monster,
    pool: &[&Rune],
    gear: &GearPool,
    criteria: &BuildCriteria,
) -> (SearchOutcome, SearchStats) {
    let clock = Instant::now();
    let mut info = SearchStats::default();
    let outcome = find_best(m, pool, gear, criteria, &mut info);
    info.elapsed = clock.elapsed();
    (outcome, info)
}

/// Un build qui respecte les critères, le premier trouvé, ou `None` s'il n'y en a aucun : une
/// recherche « existe-t-il », avec le filtre de dominance, qui s'arrête au premier build. Lequel
/// sort dépend des threads ; son existence, non. Compteurs sans les candidats par slot.
pub fn any_build(
    m: &Monster,
    pool: &[&Rune],
    gear: &GearPool,
    criteria: &BuildCriteria,
) -> (Option<Build>, SearchStats) {
    let clock = Instant::now();
    let mut info = SearchStats::default();
    if STOP.stopped() {
        return (None, info);
    }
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
        gear,
        criteria,
        &score_of,
        true,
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
    let ids = Ids::new(pool, gear);
    (found.map(|(_, idx)| ids.build(&idx)), info)
}

/// Les jeux de runes d'un monstre qui respectent ses critères, du meilleur score au moins bon (à
/// score égal, dans l'ordre d'exploration), sans filtre de dominance sur les runes : une rune
/// dominée pour ce monstre peut laisser la meilleure à un autre. Ils arrivent par paquets, de
/// taille doublée à chaque fois : chaque paquet est une recherche qui repasse par tous les builds
/// déjà rendus.
///
/// Un jeu de runes ne sort qu'une fois, avec son meilleur équipement (filtré par dominance). Ses
/// autres équipements, s'il en faut (un artefact qu'un autre monstre doit garder), se cherchent à
/// part : `best_build` sur ses 6 runes et le pool d'équipement privé des artefacts écartés (voir
/// `assign::solve_priority`).
pub struct Builds {
    problem: Option<Problem>,
    ids: Ids,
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
    pub fn new(m: &Monster, pool: &[&Rune], gear: &GearPool, criteria: &BuildCriteria) -> Builds {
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
            gear,
            criteria,
            &score_of,
            true,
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
            stats.gear_candidates = p.gear_candidates.clone();
            stats.branches = p.split().1;
        }
        Builds {
            problem,
            ids: Ids::new(pool, gear),
            offset: stats::score(m, &bare_sheet(m), &criteria.weights),
            queue: VecDeque::new(),
            after: None,
            cap: 16,
            exhausted: false,
            stats,
        }
    }

    /// Écarte une rune des builds à venir, ceux déjà en file compris. Un artefact ne s'écarte pas
    /// ici : le jeu de runes qui le porte resterait permis avec un autre équipement, mais à un
    /// score plus bas que sa place dans l'énumération (le solveur cherche cet équipement à part).
    pub fn ban(&mut self, id: RuneId) {
        let Some(i) = self.ids.runes.iter().position(|r| r.1 == id) else {
            return;
        };
        if let Some(p) = &mut self.problem {
            p.banned[i] = true;
        }
        self.queue.retain(|h| !h.idx.contains(&i));
    }
}

impl Iterator for Builds {
    type Item = Build;

    fn next(&mut self) -> Option<Build> {
        if STOP.stopped() {
            self.queue.clear();
            return None;
        }
        if self.queue.is_empty() && !self.exhausted {
            let p = self.problem.as_ref()?;
            let clock = Instant::now();
            let hits = p.next_batch(self.after, self.cap, self.offset, &mut self.stats);
            self.stats.elapsed += clock.elapsed();
            if STOP.stopped() {
                // Un paquet interrompu n'est pas dans l'ordre : on n'en rend rien.
                return None;
            }
            self.exhausted = hits.len() < self.cap;
            self.after = hits.last().copied().or(self.after);
            self.cap = (self.cap * 2).min(1 << 12);
            self.queue.extend(hits);
        }
        let hit = self.queue.pop_front()?;
        Some(self.ids.build(&hit.idx))
    }
}

/// Les ids derrière les index d'un `Problem` : les runes du pool, puis les artefacts, puis les
/// reliques ; au-delà, « aucun ».
struct Ids {
    /// (slot, id) de chaque rune du pool.
    runes: Vec<(u8, RuneId)>,
    /// (slot, id) de chaque artefact.
    artifacts: Vec<(u8, u64)>,
    relics: Vec<u64>,
}

impl Ids {
    fn new(pool: &[&Rune], gear: &GearPool) -> Ids {
        Ids {
            runes: pool.iter().map(|r| (r.slot, r.id)).collect(),
            artifacts: gear.artifacts.iter().map(|a| (a.slot, a.id)).collect(),
            relics: gear.relics.iter().map(|r| r.id).collect(),
        }
    }

    fn build(&self, idx: &[usize; LEVELS]) -> Build {
        let (r, a) = (self.runes.len(), self.artifacts.len());
        let mut runes = Vec::with_capacity(6);
        let mut artifacts = [None; 2];
        let mut relic = None;
        for &i in idx {
            if i < r {
                runes.push(self.runes[i]);
            } else if i < r + a {
                let (slot, id) = self.artifacts[i - r];
                artifacts[usize::from(slot.clamp(1, 2) - 1)] = Some(id);
            } else if let Some(&id) = self.relics.get(i - r - a) {
                relic = Some(id);
            }
        }
        runes.sort();
        Build {
            runes: std::array::from_fn(|k| runes.get(k).map_or(0, |x| x.1)),
            artifacts,
            relic,
        }
    }
}

/// Les min/max des critères, ramenés sur la somme runes + sets + équipement.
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
    // Les contraintes deviennent des écarts à la fiche sans runes.
    let shift = shift_of(m, criteria);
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
    gear: &GearPool,
    criteria: &BuildCriteria,
    info: &mut SearchStats,
) -> SearchOutcome {
    let stopped = || SearchOutcome::NoBuild {
        reason: STOPPED_REASON.into(),
    };
    if STOP.stopped() {
        return stopped();
    }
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
    // Le score d'une fiche vaut l'objectif de ses runes, sets et équipement plus celui de la
    // fiche nue (la part dérivée est absolue).
    let offset = stats::score(m, &bare_sheet(m), &weights);
    let main = Problem::new(
        m,
        pool,
        gear,
        criteria,
        &score_of,
        true,
        lo.clone(),
        hi.clone(),
        true,
        derived.clone(),
        &criteria.score_cap,
    );
    let found = main.map(|p| {
        info.candidates = p.candidates.clone();
        info.gear_candidates = p.gear_candidates.clone();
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
            let build = Ids::new(pool, gear).build(&idx);
            let mut runes: Vec<&Rune> = idx
                .iter()
                .filter(|&&i| i < pool.len())
                .map(|&i| pool[i])
                .collect();
            runes.sort_by_key(|r| r.slot);
            let score = build_score(m, &runes, &gear.loadout(&build), criteria);
            return SearchOutcome::Found { build, score };
        }
        // Arrêté sans build : on ne sait pas pourquoi (les relances ne tourneraient pas non plus).
        Ok(None) if STOP.stopped() => return stopped(),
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
                    gear,
                    criteria,
                    &none,
                    false,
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
                gear,
                criteria,
                &stat_of,
                false,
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
    if STOP.stopped() {
        return stopped();
    }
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
/// Effets d'artefacts au max de tous les candidats et propriété de relique figée à son max au
/// coin : `v` grandit avec eux, et reste log-concave une fois ceux-ci figés.
#[derive(Clone)]
struct Tangent {
    log_v0: f64,
    a: Stats,
    /// a·x0.
    ax0: f64,
    /// Σ, des niveaux k au dernier, du meilleur a·(stats) d'un candidat du niveau.
    suf: [f64; LEVELS + 1],
}

/// Les effets d'artefacts que lit `DMG`, à plat : CD S1 à S4, CD cible unique, CD sur PV hauts,
/// dégâts en plus (PV, ATK, DEF, SPD), dégâts infligés par élément, CD sur PV bas, CD de
/// première attaque.
const DMG_FIELDS: usize = 17;

fn dmg_fields(m: &DmgMods) -> [f64; DMG_FIELDS] {
    let mut out = [0.0; DMG_FIELDS];
    out[..4].copy_from_slice(&m.skill_cd);
    out[4] = m.single_cd;
    out[5] = m.high_hp_cd;
    out[6..10].copy_from_slice(&m.additional);
    out[10..15].copy_from_slice(&m.element_dmg);
    out[15] = m.low_hp_cd;
    out[16] = m.first_hit_cd;
    out
}

/// Le terme dérivé de l'objectif d'un `Problem`, et les minimums dérivés.
#[derive(Clone)]
struct DerivedTerm {
    m: Monster,
    /// Sans équipement (la recherche passe le sien) ; sans uses si `DMG` ne compte pas.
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
        // La recherche choisit l'équipement : celui des critères n'y entre pas.
        d.gear = GearEffects::default();
        let live = |i: usize| i != Derived::Dmg as usize || !d.uses.is_empty();
        let lo: Vec<(usize, f64)> = (0..3)
            .filter(|&i| live(i))
            .filter_map(|i| d.min[i].map(|v| (i, v)))
            .collect();
        let negative = (0..3).any(|i| live(i) && d.weights[i] < 0.0);
        let dmg = Derived::Dmg as usize;
        // `DMG` sans minimum ni poids (un poids `DMG` converti en poids de fiche) : inutile de le
        // calculer à chaque nœud.
        if !lo.iter().any(|b| b.0 == dmg) && d.weights[dmg] == 0.0 {
            d.uses.clear();
        }
        Some(DerivedTerm {
            m: m.clone(),
            negative,
            c: d,
            shift: *shift,
            lo,
            goal: None,
            tangents: [None, None, None],
        })
    }

    /// Les valeurs avec une vitesse continue `SPD + 1` (≥ `ceil(SPD)`) : un majorant, affine en
    /// SPD, que la tangente peut borner.
    fn values_relaxed(
        &self,
        c: &DerivedCriteria,
        offsets: &Stats,
        mods: &DmgMods,
        relic: &RelicBonus,
    ) -> [f64; 3] {
        let sheet: Stats = std::array::from_fn(|i| self.shift[i] + offsets[i]);
        c.values_with(&self.m, &sheet, sheet[Sheet::Spd] + 1.0, mods, &|_| *relic)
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
    /// et le coin `suf_max[0] + set0` connus ; `mods` : les effets d'artefacts au max, `relic` :
    /// la meilleure propriété de relique possible selon les stats lues.
    fn with_tangents(
        mut self,
        slots: &[Vec<Cand>],
        suf_max: &[Stats; LEVELS + 1],
        set0: &Stats,
        mods: &DmgMods,
        relic: &dyn Fn(&Stats) -> RelicBonus,
    ) -> Self {
        self.tangents = [None, None, None];
        let x0: Stats = std::array::from_fn(|j| suf_max[0][j] + set0[j]);
        // La propriété figée à sa valeur au coin, vitesse continue comprise : elle ne baisse
        // jamais en dessous (les stats lues ne font que baisser).
        let sheet0: Stats = std::array::from_fn(|i| self.shift[i] + x0[i]);
        let read0 = derived::relic_read(
            &self.m.base,
            &self.c.combat_pct,
            &sheet0,
            sheet0[Sheet::Spd] + 1.0,
        );
        let relic = relic(&read0);
        let v0 = self.values_relaxed(&self.c, &x0, mods, &relic);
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
                        && mods.additional.iter().all(|&a| a == 0.0)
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
                let base = self.values_relaxed(c, &x0, mods, &relic)[i];
                let v = self.values_relaxed(c, &x, mods, &relic)[i];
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
                        .filter(|c| self.values_relaxed(c, &x0, mods, &relic)[i] > 0.0)
                        .map(|c| slope(c, j))
                        .fold(f64::INFINITY, f64::min)
                })
            } else {
                std::array::from_fn(|j| slope(&self.c, j))
            };
            let dot = |s: &Stats| (0..8).map(|j| a[j] * s[j]).sum::<f64>();
            let mut suf = [0.0; LEVELS + 1];
            for k in (0..slots.len()).rev() {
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
    fn only(mut self, i: usize) -> DerivedTerm {
        if i != Derived::Dmg as usize {
            self.c.uses.clear();
        }
        DerivedTerm {
            lo: vec![],
            goal: Some(i),
            negative: false,
            ..self
        }
    }

    /// `[DMG, EHP, EHP_D]` d'un écart (runes + sets + mains d'équipement) à la fiche sans runes,
    /// avec ces effets d'artefacts et cette propriété de relique.
    fn values(
        &self,
        offsets: &Stats,
        mods: &DmgMods,
        relic: &dyn Fn(&Stats) -> RelicBonus,
    ) -> [f64; 3] {
        let sheet: Stats = std::array::from_fn(|i| self.shift[i] + offsets[i]);
        let speed = stats::ceil_speed(sheet[Sheet::Spd]);
        self.c.values_with(&self.m, &sheet, speed, mods, relic)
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
    /// avoir hautes, puis basses (poids négatif). `additional` : les dégâts en plus possibles.
    fn deps(&self, additional: &[f64; 4]) -> (Vec<usize>, Vec<usize>) {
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
                            .zip(*additional)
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

    /// Le terme lit-il la propriété d'une relique de cette famille ? `DMG` lit l'ATK, la DEF, les
    /// PV et le DMG% ; `EHP` et `EHP_D` les PV et la DEF.
    fn reads_relic(&self, family: RelicFamily) -> bool {
        let dmg = !self.c.uses.is_empty();
        let ehp = (1..3).any(|i| match self.goal {
            Some(g) => g == i,
            None => self.c.weights[i] != 0.0 || self.lo.iter().any(|b| b.0 == i),
        });
        match family {
            RelicFamily::Valiant | RelicFamily::Conquest => dmg,
            RelicFamily::Timeless | RelicFamily::Primal => dmg || ehp,
            RelicFamily::Resolute | RelicFamily::Restore => false,
        }
    }

    /// Les effets d'artefacts (`dmg_fields`) que lit le `DMG` de ce terme, et s'il vaut mieux
    /// les avoir hauts (sinon égaux : poids `DMG` négatif) ; `None` si `DMG` ne compte pas.
    fn mods_rule(&self) -> Option<([bool; DMG_FIELDS], bool)> {
        if self.c.uses.is_empty() {
            return None;
        }
        let mut mask = [false; DMG_FIELDS];
        for u in &self.c.uses {
            if let Some(i) = usize::from(u.skill.slot).checked_sub(1).filter(|&i| i < 4) {
                mask[i] = true;
            }
            mask[4] |= !u.skill.aoe;
            for foe in &u.foes {
                if let Some(e) = (1..=5u8).find(|&e| element_name(e) == foe.element) {
                    mask[10 + usize::from(e - 1)] = true;
                }
            }
        }
        // CD sur PV hauts ou bas : lus selon les PV des cibles (`target_low_hp`).
        let target = self.c.target_low_hp.map_or(100.0, |p| p.clamp(0.0, 100.0));
        mask[5] = target > 0.0;
        mask[15] = target < 100.0;
        mask[6..10].fill(true);
        mask[16] = true;
        let dmg = Derived::Dmg as usize;
        let up = self.goal == Some(dmg) || self.c.weights[dmg] >= 0.0;
        Some((mask, up))
    }
}

/// Niveau d'un `Problem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Rune,
    Artifact,
    Relic,
}

#[derive(Debug, Clone, Copy)]
struct Cand {
    /// Objectif linéaire des stats, plus `extra`.
    value: f64,
    /// Valeur hors fiche (équipement) : exacte pour un artefact, un majorant pour une relique.
    extra: f64,
    stats: Stats,
    set: u8,
    /// Index global : dans le pool de runes, puis les artefacts, puis les reliques ; « aucun »
    /// au-delà.
    idx: usize,
}

struct Combo {
    /// (set, pièces demandées).
    need: Vec<(u8, u8)>,
    /// Borne haute des bonus de set d'un build qui respecte la combinaison : objectif, puis stats.
    ub_value: f64,
    ub: Stats,
}

/// La propriété unique des reliques dans la recherche : exacte à la feuille.
struct RelicTerm {
    /// Niveau de la relique.
    level: usize,
    /// Propriété de chaque relique du pool, par index (global − premier index de relique).
    props: Vec<RelicProperty>,
    base: Stats,
    combat_pct: [f64; 3],
    shift: Stats,
    /// Score d'un point de % de la base en PV, ATK et DEF, et d'un point de DMG% (Conquest).
    per_pct: [f64; 3],
    conquest: f64,
}

impl RelicTerm {
    /// Les stats lues d'un écart à la fiche sans runes.
    fn read(&self, offsets: &Stats) -> Stats {
        let sheet: Stats = std::array::from_fn(|i| self.shift[i] + offsets[i]);
        derived::relic_read(
            &self.base,
            &self.combat_pct,
            &sheet,
            stats::ceil_speed(sheet[Sheet::Spd]),
        )
    }

    /// Valeur hors fiche d'une propriété.
    fn value(&self, b: &RelicBonus) -> f64 {
        self.per_pct[0] * b.hp_pct
            + self.per_pct[1] * b.atk_pct
            + self.per_pct[2] * b.def_pct
            + self.conquest * b.dmg_pct
    }
}

const L1: usize = LEVELS + 1;

struct Problem {
    /// Candidats par niveau, dans l'ordre d'exploration (runes, puis équipement), triés par
    /// objectif décroissant.
    slots: Vec<Vec<Cand>>,
    kinds: Vec<Kind>,
    /// (avant, après) le filtre de dominance, par slot 1 à 6.
    candidates: Vec<(usize, usize)>,
    /// Pareil pour les artefacts des slots 1 et 2 et la relique.
    gear_candidates: Vec<(usize, usize)>,
    /// Somme des meilleurs (objectif, stats max, stats min, valeur hors fiche) des niveaux à
    /// partir de k.
    suf_value: [f64; L1],
    suf_max: [Stats; L1],
    suf_min: [Stats; L1],
    suf_extra: [f64; L1],
    /// Somme, champ par champ, du max des effets d'artefacts des niveaux à partir de k.
    suf_mods: [DmgMods; L1],
    /// Un niveau d'artefact à partir de k.
    art_from: [bool; L1],
    /// Slots de rune à partir de k.
    runes_left: [usize; L1],
    /// avail[k][s] : nombre de slots à partir de k qui ont un candidat du set s.
    avail: [[u8; 256]; L1],
    combos: Vec<Combo>,
    pieces: [u8; 256],
    set_value: [f64; 256],
    set_stats: [Stats; 256],
    /// Contraintes (stat, écart) sur la somme runes + sets + mains d'équipement.
    lo: Vec<(usize, f64)>,
    hi: Vec<(usize, f64)>,
    /// L'objectif est linéaire : sa pente par stat, et le plafond `hi` de chaque stat.
    grad: Stats,
    cap: Stats,
    /// Plafonds de score en écart à la fiche sans runes (infini sans plafond) : l'objectif
    /// d'une stat de pente positive s'arrête là.
    score_cap: Stats,
    /// Énumération : candidats (par index global) écartés en cours de route (`Builds::ban`).
    banned: Vec<bool>,
    /// Terme dérivé de l'objectif et minimums dérivés ; `None` sans critère dérivé.
    derived: Option<DerivedTerm>,
    /// Index globaux : premier artefact, première relique, « aucun ».
    first_artifact: usize,
    first_relic: usize,
    none_idx: usize,
    /// Effets de dégâts de chaque artefact du pool.
    art_mods: Vec<DmgMods>,
    /// `None` sans niveau de relique.
    relic: Option<RelicTerm>,
    /// Propriétés des reliques candidates, pour les bornes avant la relique.
    open_relics: Vec<RelicProperty>,
}

#[derive(Clone)]
struct State {
    counts: [u8; 256],
    partial: Stats,
    value: f64,
    /// Σ des valeurs hors fiche posées (dans `value`).
    extra: f64,
    /// Σ des effets d'artefacts posés.
    mods: DmgMods,
    sets: [u8; LEVELS],
    chosen: [usize; LEVELS],
    /// Place de chaque candidat posé dans son niveau : l'ordre d'exploration.
    pos: [u32; LEVELS],
    /// Meilleur build de la branche (passe 1), ou le premier assez bon (passe 2).
    best: Option<(f64, [usize; LEVELS], [u32; LEVELS])>,
    /// Énumération : les meilleurs builds vus par ce thread, le dernier dans l'ordre en tête.
    heap: BinaryHeap<Hit>,
    /// Index de la branche de tête, dans l'ordre d'exploration.
    branch: usize,
    nodes: u64,
    pruned: u64,
    /// Nœuds visités, pour lire `STOP` tous les 1024.
    ticks: u32,
    /// L'arrêt est tombé : la branche remonte sans rien explorer de plus.
    halt: bool,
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
    /// Les candidats bannis restent dehors (meilleur équipement d'une énumération).
    banned: bool,
}

impl Pass {
    fn new(floor: Option<f64>, first: usize, stop: f64) -> Pass {
        Pass {
            floor,
            best: AtomicU64::new(key(f64::NEG_INFINITY)),
            first: AtomicUsize::new(first),
            stop,
            publish: None,
            collect: None,
            banned: false,
        }
    }
}

/// Un build dans l'ordre d'énumération : objectif décroissant, puis ordre d'exploration. Plus
/// petit = plus tôt ; `idx` ne compte pas dans l'ordre.
#[derive(Debug, Clone, Copy)]
struct Hit {
    total: f64,
    pos: [u32; LEVELS],
    idx: [usize; LEVELS],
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
    /// Index globaux.
    idx: [usize; LEVELS],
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

/// Le poids d'une propriété de relique dans la valeur hors fiche : celui de la stat qu'elle
/// donne (pente `grad`), ou d'un point de DMG% (Conquest).
fn family_weight(family: RelicFamily, grad: &Stats, conquest: f64) -> f64 {
    match family {
        RelicFamily::Valiant => grad[Sheet::Atk],
        RelicFamily::Timeless => grad[Sheet::Def],
        RelicFamily::Primal => grad[Sheet::Hp],
        RelicFamily::Conquest => conquest,
        RelicFamily::Resolute | RelicFamily::Restore => 0.0,
    }
}

impl Problem {
    // Objectif linéaire et terme dérivé à part : la plupart des appels n'ont pas le second.
    // `scored` : l'objectif est celui des critères, la valeur hors fiche de l'équipement compte.
    #[allow(clippy::too_many_arguments)]
    fn new(
        m: &Monster,
        pool: &[&Rune],
        gear: &GearPool,
        c: &BuildCriteria,
        obj: &dyn Fn(&Stats) -> f64,
        scored: bool,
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
                            extra: 0.0,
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

        // L'équipement : index globaux après les runes du pool, « aucun » en dernier.
        let first_artifact = pool.len();
        let first_relic = first_artifact + gear.artifacts.len();
        let none_idx = first_relic + gear.relics.len();
        let grad: Stats = std::array::from_fn(|i| {
            let mut e = [0.0; 8];
            e[i] = 1.0;
            obj(&e)
        });
        let gv = if scored {
            GearValue::of(m, c)
        } else {
            GearValue::default()
        };
        let art_mods: Vec<DmgMods> = gear.artifacts.iter().map(|a| artifact_mods(a)).collect();
        let none = Cand {
            value: obj(&[0.0; 8]),
            extra: 0.0,
            stats: [0.0; 8],
            set: NO_SET,
            idx: none_idx,
        };
        let sorted = |mut v: Vec<Cand>| {
            v.sort_by(|a, b| b.value.total_cmp(&a.value));
            v
        };
        let fits = |a: &Artifact, slot: u8| a.slot == slot && artifact_fits(m, c, a);
        let mut artifacts: [Vec<Cand>; 2] = [1u8, 2].map(|slot| {
            let cands = gear
                .artifacts
                .iter()
                .enumerate()
                .filter(|(_, a)| fits(a, slot));
            sorted(
                cands
                    .map(|(j, a)| {
                        let stats = main_points(m, a.main);
                        let extra = if scored {
                            artifact_extra(m, a, c, &gv)
                        } else {
                            0.0
                        };
                        Cand {
                            value: obj(&stats) + extra,
                            extra,
                            stats,
                            set: NO_SET,
                            idx: first_artifact + j,
                        }
                    })
                    .chain([none])
                    .collect(),
            )
        });
        // La propriété unique compte à la feuille : ici, la main seule.
        let mut relics = sorted(
            gear.relics
                .iter()
                .enumerate()
                .map(|(j, r)| {
                    let stats = main_points(m, r.main);
                    Cand {
                        value: obj(&stats),
                        extra: 0.0,
                        stats,
                        set: NO_SET,
                        idx: first_relic + j,
                    }
                })
                .chain([none])
                .collect(),
        );
        let mods_of = |i: usize| {
            (first_artifact..first_relic)
                .contains(&i)
                .then(|| &art_mods[i - first_artifact])
        };
        let props: Vec<RelicProperty> = gear.relics.iter().map(|r| RelicProperty::of(r)).collect();
        let prop_of = |i: usize| {
            (first_relic..none_idx)
                .contains(&i)
                .then(|| &props[i - first_relic])
        };

        // Les stats d'un terme dérivé comptent comme si elles avaient un minimum (ou un plafond,
        // sous un poids négatif) : le terme croît avec chacune.
        let additional = artifacts
            .iter()
            .flatten()
            .filter_map(|c| mods_of(c.idx))
            .fold([0.0f64; 4], |acc, m| {
                std::array::from_fn(|i| acc[i].max(m.additional[i]))
            });
        let (mut up, mut down) = match &derived {
            None => (lo.clone(), hi.clone()),
            Some(d) => {
                let (u, w) = d.deps(&additional);
                let extra = |v: Vec<usize>| v.into_iter().map(|i| (i, 0.0));
                (
                    lo.iter().copied().chain(extra(u)).collect(),
                    hi.iter().copied().chain(extra(w)).collect::<Vec<_>>(),
                )
            }
        };
        // La propriété d'une relique croît avec sa stat lue : la stat compte comme son effet,
        // valeur hors fiche et terme dérivé.
        let negative = derived.as_ref().is_some_and(|d| d.negative);
        let weight = |p: &RelicProperty| family_weight(p.family, &grad, gv.conquest);
        for p in &props {
            let read = p.stat.sheet() as usize;
            let in_derived = derived.as_ref().is_some_and(|d| d.reads_relic(p.family));
            let w = if scored { weight(p) } else { 0.0 };
            if w > 0.0 || in_derived {
                up.push((read, 0.0));
            }
            if w < 0.0 || (in_derived && negative) {
                down.push((read, 0.0));
            }
        }
        // Plafonds de score : au-delà, une stat ne compte plus. Une rune ne domine alors une autre
        // que si elle a autant de ces stats et un objectif au moins égal sans elles.
        let fiche0 = bare_sheet(m);
        let score_cap: Stats = std::array::from_fn(|i| match score_cap[i] {
            Some(v) if grad[i] > 0.0 => v - fiche0[i],
            _ => f64::INFINITY,
        });
        let capped_grad: Vec<(usize, f64)> = (0..8)
            .filter(|&i| score_cap[i].is_finite())
            .map(|i| (i, grad[i]))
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
                    *cands =
                        undominated(std::mem::take(cands), &up, &down, &capped_grad, &|_, _| {
                            true
                        });
                }
                (before, cands.len())
            })
            .collect();

        // Équipement : toujours filtré (voir `Builds`). Un artefact en domine un autre s'il a
        // au moins autant de chaque effet que lit `DMG` et de chaque effet à poids écrit.
        let rule = derived.as_ref().and_then(DerivedTerm::mods_rule);
        let zero = DmgMods::default();
        let art_of = |i: usize| {
            (first_artifact..first_relic)
                .contains(&i)
                .then(|| gear.artifacts[i - first_artifact])
        };
        let art_more = |b: &Cand, x: &Cand| {
            let mods_ok = rule.is_none_or(|(mask, up)| {
                let fb = dmg_fields(mods_of(b.idx).unwrap_or(&zero));
                let fx = dmg_fields(mods_of(x.idx).unwrap_or(&zero));
                (0..DMG_FIELDS)
                    .all(|f| !mask[f] || if up { fb[f] >= fx[f] } else { fb[f] == fx[f] })
            });
            let sum = |cand: &Cand, id: u16| art_of(cand.idx).map_or(0.0, |a| effect_sum(a, id));
            mods_ok
                && c.gear.named.iter().all(|&(id, w)| {
                    let (vb, vx) = (sum(b, id), sum(x, id));
                    if w >= 0.0 { vb >= vx } else { vb <= vx }
                })
        };
        // Une relique en domine une autre de même famille et même stat lue si sa propriété vaut
        // au moins autant pour toute stat lue : seuil au plus égal, bonus au moins égal.
        let relic_more = |b: &Cand, x: &Cand| match (prop_of(b.idx), prop_of(x.idx)) {
            (Some(p), Some(q)) if p.family == q.family && p.stat == q.stat => {
                let step = |r: &RelicProperty| {
                    if r.threshold > 0.0 {
                        r.threshold
                    } else {
                        f64::INFINITY
                    }
                };
                let gain = |r: &RelicProperty| if r.threshold > 0.0 { r.bonus } else { 0.0 };
                if (!scored || weight(p) >= 0.0) && !negative {
                    step(p) <= step(q) && gain(p) >= gain(q)
                } else {
                    step(p) == step(q) && gain(p) == gain(q)
                }
            }
            _ => false,
        };
        let mut gear_candidates = Vec::with_capacity(3);
        for cands in &mut artifacts {
            let before = cands.len();
            *cands = undominated(std::mem::take(cands), &up, &down, &capped_grad, &art_more);
            gear_candidates.push((before, cands.len()));
        }
        let before = relics.len();
        relics = undominated(relics, &up, &down, &capped_grad, &relic_more);
        gear_candidates.push((before, relics.len()));

        let mut slots: Vec<Vec<Cand>> = order
            .into_iter()
            .map(|k| std::mem::take(&mut by_slot[k]))
            .collect();
        let mut kinds = vec![Kind::Rune; RUNE_LEVELS];
        let [art1, art2] = artifacts;
        for (kind, cands) in [
            (Kind::Artifact, art1),
            (Kind::Artifact, art2),
            (Kind::Relic, relics),
        ] {
            // Un niveau qui n'a que « aucun » ne sert à rien.
            if cands.iter().any(|x| x.idx != none_idx) {
                slots.push(cands);
                kinds.push(kind);
            }
        }
        let relic_level = kinds.iter().position(|&k| k == Kind::Relic);
        // Seules comptent pour les bornes les propriétés que lit le terme dérivé.
        let open_relics: Vec<RelicProperty> = relic_level.map_or(vec![], |r| {
            slots[r]
                .iter()
                .filter_map(|x| prop_of(x.idx))
                .filter(|p| derived.as_ref().is_some_and(|d| d.reads_relic(p.family)))
                .copied()
                .collect()
        });
        let shift = shift_of(m, c);

        let mut problem = Problem {
            banned: vec![false; none_idx + 1],
            slots,
            kinds,
            candidates,
            gear_candidates,
            suf_value: [0.0; L1],
            suf_max: [[0.0; 8]; L1],
            suf_min: [[0.0; 8]; L1],
            suf_extra: [0.0; L1],
            suf_mods: [DmgMods::default(); L1],
            art_from: [false; L1],
            runes_left: [0; L1],
            avail: [[0u8; 256]; L1],
            combos: Vec::new(),
            pieces,
            set_value,
            set_stats,
            lo,
            hi,
            grad,
            cap: [f64::INFINITY; 8],
            score_cap,
            derived: None,
            first_artifact,
            first_relic,
            none_idx,
            art_mods,
            relic: None,
            open_relics,
        };
        problem.fill_suffixes();

        // Meilleur bonus d'un set 4 pièces / 2 pièces présent dans le pool, par dimension
        // (objectif, puis les 8 stats).
        let present: Vec<usize> = (0..256).filter(|&s| problem.avail[0][s] > 0).collect();

        // Une stat dont chaque apport (runes, sets, mains) est entier n'a que des sommes
        // entières : ses bornes s'arrondissent sans rien perdre (la vitesse sous un speed tune,
        // surtout).
        let integral = |x: f64| (x - x.round()).abs() < EPS;
        let whole: [bool; 8] = std::array::from_fn(|i| {
            problem.slots.iter().flatten().all(|c| integral(c.stats[i]))
                && present.iter().all(|&s| integral(set_stats[s][i]))
        });
        for (_, v) in problem.lo.iter_mut().filter(|b| whole[b.0]) {
            *v = (*v - EPS).ceil();
        }
        for (_, v) in problem.hi.iter_mut().filter(|b| whole[b.0]) {
            *v = (*v + EPS).floor();
        }
        for &(i, v) in &problem.hi {
            problem.cap[i] = problem.cap[i].min(v);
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
        problem.combos = needs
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

        let set0 = problem
            .set_bound(0, &[0; 256])
            .map_or([0.0; 8], |(_, ub)| ub);
        // La propriété de chaque relique, majorée sur le max atteignable de sa stat lue : sa
        // valeur hors fiche (≥ 0 : une propriété sans valeur ne fait jamais mieux que rien).
        if let Some(level) = relic_level {
            let per = |f: Sheet| {
                if scored {
                    grad[f] * m.base[f] / 100.0
                } else {
                    0.0
                }
            };
            let term = RelicTerm {
                level,
                props,
                base: m.base,
                combat_pct: c.derived.combat_pct,
                shift,
                per_pct: [per(Sheet::Hp), per(Sheet::Atk), per(Sheet::Def)],
                conquest: if scored { gv.conquest } else { 0.0 },
            };
            let top: Stats =
                std::array::from_fn(|i| (problem.suf_max[0][i] + set0[i]).min(problem.cap[i]));
            let read = term.read(&top);
            for x in &mut problem.slots[level] {
                if let Some(p) = (first_relic..none_idx)
                    .contains(&x.idx)
                    .then(|| &term.props[x.idx - first_relic])
                {
                    x.extra = term.value(&p.bonus(&read)).max(0.0);
                    x.value += x.extra;
                }
            }
            problem.slots[level].sort_by(|a, b| b.value.total_cmp(&a.value));
            problem.relic = Some(term);
            problem.fill_suffixes();
        }
        if let Some(d) = derived {
            let open = |read: &Stats| problem.open_bonus(read);
            let d = d.with_tangents(
                &problem.slots,
                &problem.suf_max,
                &set0,
                &problem.suf_mods[0],
                &open,
            );
            problem.derived = Some(d);
        }
        Ok(problem)
    }

    /// Les sommes à partir de chaque niveau (`suf_*`, `avail`, `art_from`, `runes_left`).
    fn fill_suffixes(&mut self) {
        let n = self.slots.len();
        for k in (0..n).rev() {
            let cands = &self.slots[k];
            self.suf_value[k] = self.suf_value[k + 1] + cands[0].value;
            let extra = cands.iter().map(|c| c.extra).fold(f64::MIN, f64::max);
            self.suf_extra[k] = self.suf_extra[k + 1] + extra;
            self.avail[k] = self.avail[k + 1];
            self.runes_left[k] = self.runes_left[k + 1];
            self.suf_mods[k] = self.suf_mods[k + 1];
            self.art_from[k] = self.art_from[k + 1];
            match self.kinds[k] {
                Kind::Rune => {
                    self.runes_left[k] += 1;
                    let mut seen = [false; 256];
                    for cand in cands {
                        if !std::mem::replace(&mut seen[cand.set as usize], true) {
                            self.avail[k][cand.set as usize] += 1;
                        }
                    }
                }
                Kind::Artifact => {
                    self.art_from[k] = true;
                    let best = cands
                        .iter()
                        .filter_map(|c| self.art_mods_of(c.idx))
                        .fold(DmgMods::default(), |acc, m| acc.max(m));
                    self.suf_mods[k] = self.suf_mods[k + 1].plus(&best);
                }
                Kind::Relic => {}
            }
            for i in 0..8 {
                let col = cands.iter().map(|c| c.stats[i]);
                self.suf_max[k][i] = self.suf_max[k + 1][i] + col.clone().fold(f64::MIN, f64::max);
                self.suf_min[k][i] = self.suf_min[k + 1][i] + col.fold(f64::MAX, f64::min);
            }
        }
    }

    fn art_mods_of(&self, i: usize) -> Option<&DmgMods> {
        (self.first_artifact..self.first_relic)
            .contains(&i)
            .then(|| &self.art_mods[i - self.first_artifact])
    }

    fn relic_of(&self, i: usize) -> Option<&RelicProperty> {
        let r = self.relic.as_ref()?;
        (self.first_relic..self.none_idx)
            .contains(&i)
            .then(|| &r.props[i - self.first_relic])
    }

    /// La meilleure propriété des reliques candidates, champ par champ, pour ces stats lues.
    fn open_bonus(&self, read: &Stats) -> RelicBonus {
        self.open_relics
            .iter()
            .fold(RelicBonus::default(), |acc, p| acc.max(&p.bonus(read)))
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

    /// Meilleur build : (objectif, index globaux). La recherche s'arrête dès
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
    ) -> Option<(f64, [usize; LEVELS])> {
        let pass = |floor: Option<f64>, first| Pass {
            publish: publish.filter(|_| floor.is_none()),
            ..Pass::new(floor, first, stop)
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
                        if b >= count || b > pass.first.load(Relaxed) || STOP.stopped() {
                            break;
                        }
                        let st = self.branch(b, depth, pass, BinaryHeap::new());
                        let found = st.best.map(|(objective, idx, _)| Found {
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
        // Arrêté : le meilleur de la passe 1, sans la passe 2 (qui ne ferait que le départager).
        let two = one.best.filter(|_| track && !STOP.stopped()).map(|top| {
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
        match two {
            Some(t) if STOP.stopped() => t.best.or(one.best),
            Some(t) => t.best,
            None => one.best,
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
            publish: Some(offset),
            collect: Some((after, cap)),
            ..Pass::new(None, usize::MAX, f64::INFINITY)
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
                    if b >= count || STOP.stopped() {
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

    /// Branche de tête n° b : ses `depth` premiers niveaux fixés, puis la recherche en
    /// profondeur. Son état final : son build (s'il y en a un), ses nœuds et ses candidats
    /// élagués, et `heap` complété en énumération.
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
            extra: 0.0,
            mods: DmgMods::default(),
            sets: [NO_SET; LEVELS],
            chosen: [self.none_idx; LEVELS],
            pos: [0; LEVELS],
            best: None,
            heap,
            branch: b,
            nodes: 0,
            pruned: 0,
            ticks: 0,
            halt: STOP.stopped(),
        };
        let mut open = !st.halt;
        for (k, &ci) in pick[..depth].iter().enumerate() {
            let c = &self.slots[k][ci];
            let ok = self.set_bound(k, &st.counts).is_some_and(|(ub_value, ub)| {
                let rest =
                    self.suf_value[k + 1] + ub_value + self.derived_bound(k, &st, None, &ub).0;
                self.admit(k, &st, c, rest, &ub, pass).is_ok()
            });
            if !ok {
                st.pruned += 1;
                open = false;
                break;
            }
            st.nodes += 1;
            self.push(&mut st, k, c, ci);
        }
        if open {
            self.dfs(depth, &mut st, pass);
        }
        st
    }

    /// Faut-il poser `c` au niveau k ? `Err(true)` : ni lui ni les suivants, moins bons (les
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
            let (derived, reach) = self.derived_bound(k + 1, st, Some(c), set_ub);
            if self.capped(k, st, c, set_ub) + derived < floor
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
        if (c.set == INTANGIBLE && st.counts[J] > 0) || (pass.banned && self.banned[c.idx]) {
            return Err(false);
        }
        let (derived, reach) = self.derived_bound(k + 1, st, Some(c), set_ub);
        let capped = self.capped(k, st, c, set_ub) + derived;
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
        st.ticks = st.ticks.wrapping_add(1);
        if st.ticks & 1023 == 0 && STOP.stopped() {
            st.halt = true;
        }
        if st.halt {
            return;
        }
        if k == self.slots.len() {
            self.leaf(st, pass);
            return;
        }
        if k == RUNE_LEVELS && pass.collect.is_some() {
            self.best_gear(k, st, pass);
            return;
        }
        let Some((ub_value, ub)) = self.set_bound(k, &st.counts) else {
            st.pruned += 1;
            return;
        };
        // Le terme dérivé, majoré sur tout ce qui reste à partir du niveau k, vaut pour chaque
        // candidat du niveau : l'arrêt sur le premier trop faible reste juste.
        let rest = self.suf_value[k + 1] + ub_value + self.derived_bound(k, st, None, &ub).0;
        let artifact = self.kinds[k] == Kind::Artifact;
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
            let saved = (st.partial, st.value, st.extra);
            let mods = artifact.then_some(st.mods);
            self.push(st, k, c, i);
            self.dfs(k + 1, st, pass);
            (st.partial, st.value, st.extra) = saved;
            if let Some(mods) = mods {
                st.mods = mods;
            }
            if c.set != NO_SET {
                st.counts[c.set as usize] -= 1;
            }
            if st.halt {
                break;
            }
        }
    }

    /// Énumération, runes posées : leur meilleur équipement, en un seul build (voir `Builds`).
    /// Une passe 1 sur les niveaux d'équipement seuls, sous le dernier des `cap` gardés.
    fn best_gear(&self, k: usize, st: &mut State, pass: &Pass) {
        let Some((_, cap)) = pass.collect else {
            return;
        };
        // Une passe 1 garde ce qui bat strictement son seuil : à égalité près, comme
        // l'énumération, l'ordre d'exploration départage ensuite (`offer`).
        let floor = match st.heap.peek() {
            Some(h) if st.heap.len() >= cap => h.total - 2.0 * EPS,
            _ => f64::NEG_INFINITY,
        };
        let local = Pass {
            best: AtomicU64::new(key(floor)),
            banned: true,
            ..Pass::new(None, usize::MAX, f64::INFINITY)
        };
        let saved = st.best.take();
        self.dfs(k, st, &local);
        if let Some((total, idx, pos)) = std::mem::replace(&mut st.best, saved) {
            self.offer(st, Hit { total, pos, idx }, pass);
        }
    }

    /// Énumération : garde `hit` s'il fait partie des `cap` premiers après `after`.
    fn offer(&self, st: &mut State, hit: Hit, pass: &Pass) {
        let Some((after, cap)) = pass.collect else {
            return;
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
            PROGRESS.best.fetch_max(key(offset + hit.total), Relaxed);
        }
    }

    /// Borne haute de l'objectif linéaire une fois `c` posé au niveau k, par stat : au plus son
    /// maximum atteignable, et au plus son plafond ; plus les valeurs hors fiche. Elle complète
    /// celle des meilleurs candidats par niveau, qui ignore les plafonds.
    fn capped(&self, k: usize, st: &State, c: &Cand, set_ub: &Stats) -> f64 {
        let partial = &st.partial;
        let linear: f64 = (0..8)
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
            .sum();
        linear + st.extra + c.extra + self.suf_extra[k + 1]
    }

    /// Borne haute du terme dérivé, et minimums dérivés encore atteignables, sur les stats
    /// majorées des niveaux à partir de `from` : celles de `st` (plus `c` s'il est posé), le
    /// maximum atteignable de chaque stat (bonus de set `set_ub` compris), plafonné ; les effets
    /// d'artefacts posés plus le max des niveaux restants ; la relique posée, ou la meilleure
    /// propriété possible. Les termes dérivés croissent avec chacun, poids linéaire négatif ou
    /// non. `(0, true)` sans terme dérivé : ce test seul reste dans les boucles chaudes.
    #[inline(always)]
    fn derived_bound(
        &self,
        from: usize,
        st: &State,
        c: Option<&Cand>,
        set_ub: &Stats,
    ) -> (f64, bool) {
        match &self.derived {
            None => (0.0, true),
            Some(d) => self.derived_reach(d, from, st, c, set_ub),
        }
    }

    #[inline(never)]
    fn derived_reach(
        &self,
        d: &DerivedTerm,
        from: usize,
        st: &State,
        c: Option<&Cand>,
        set_ub: &Stats,
    ) -> (f64, bool) {
        let now = |i: usize| st.partial[i] + c.map_or(0.0, |s| s.stats[i]);
        // Effets posés (minorant), puis plus le max des niveaux restants (majorant) ; sans
        // `DMG`, aucun n'est lu.
        let reads = !d.c.uses.is_empty();
        let placed = c.and_then(|c| self.art_mods_of(c.idx)).filter(|_| reads);
        let low_buf;
        let low: &DmgMods = match placed {
            Some(p) => {
                low_buf = st.mods.plus(p);
                &low_buf
            }
            None => &st.mods,
        };
        let high_buf;
        let high: &DmgMods = if reads && self.art_from[from] {
            high_buf = low.plus(&self.suf_mods[from]);
            &high_buf
        } else {
            low
        };
        // La relique, si son niveau est passé : celle posée (ou aucune).
        let decided: Option<Option<&RelicProperty>> = self.relic.as_ref().and_then(|r| {
            (from > r.level).then(|| {
                let i = match c {
                    Some(c) if from == r.level + 1 => c.idx,
                    _ => st.chosen[r.level],
                };
                self.relic_of(i)
            })
        });
        let fixed = |read: &Stats| match decided {
            Some(Some(p)) => p.bonus(read),
            _ => RelicBonus::default(),
        };
        let open = |read: &Stats| self.open_bonus(read);
        let relic: &dyn Fn(&Stats) -> RelicBonus =
            if decided.is_some() || self.open_relics.is_empty() {
                &fixed
            } else {
                &open
            };
        let mut up = d.values(
            &std::array::from_fn(|i| (now(i) + self.suf_max[from][i] + set_ub[i]).min(self.cap[i])),
            high,
            relic,
        );
        for (u, t) in up.iter_mut().zip(&d.tangents) {
            if let Some(t) = t {
                let placed: f64 = (0..8).map(|j| t.a[j] * (now(j) + set_ub[j])).sum();
                *u = u.min((t.log_v0 + placed + t.suf[from] - t.ax0).exp());
            }
        }
        let reach = d.lo.iter().all(|&(i, v)| up[i] >= v - EPS);
        // Sous un poids négatif, le terme se majore sur les stats minorées (bonus de set ≥ 0),
        // les effets posés seuls et la relique posée seule.
        let down = if d.negative {
            d.values(
                &std::array::from_fn(|i| now(i) + self.suf_min[from][i]),
                low,
                &fixed,
            )
        } else {
            up
        };
        (d.score(&up, &down), reach)
    }

    /// Minimums encore atteignables et maximums pas encore dépassés une fois `c` posé au niveau k.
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

    /// Borne haute des bonus de set sur les combinaisons encore réalisables depuis le niveau k,
    /// ou `None` s'il n'en reste aucune. Un Intangible posé, ou encore possible, peut combler une
    /// pièce manquante de n'importe quel set. Seuls les slots de rune restants comptent.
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
            if !feasible || missing > self.runes_left[k] + usize::from(placed) {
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

    /// Objectif linéaire et fiche (écart à la fiche sans runes) d'une feuille avec ces comptes de
    /// pièces, ou `None` si aucune combinaison n'est respectée.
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
            if s == NO_SET || st.sets[..k].contains(&s) {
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
                *s != INTANGIBLE
                    && *s != NO_SET
                    && !counts[*s as usize].is_multiple_of(self.pieces[*s as usize])
            };
            let mut sets = st.sets.iter().filter(|s| broken(s));
            if let Some(&s) = sets.next()
                && sets.all(|&x| x == s)
            {
                counts[s as usize] += 1;
            }
            self.with_sets(st, &counts)
        };
        let Some((mut total, sheet)) = chosen else {
            return;
        };
        // ponytail: la propriété de la relique (Valiant, Timeless, Primal) n'entre pas dans
        // la fiche : un minimum d'ATK, de DEF ou de PV ne la voit pas ; `DMG` et `EHP` la lisent.
        if self.lo.iter().any(|&(i, v)| sheet[i] < v - EPS)
            || self.hi.iter().any(|&(i, v)| sheet[i] > v + EPS)
        {
            return;
        }
        // La propriété de la relique, exacte sur la fiche de la feuille, remplace son majorant.
        let relic = self.relic.as_ref().and_then(|r| {
            let i = st.chosen[r.level];
            Some((
                r,
                self.relic_of(i)?,
                self.slots[r.level][st.pos[r.level] as usize].extra,
            ))
        });
        if let Some((r, p, bound)) = relic {
            total += r.value(&p.bonus(&r.read(&sheet))) - bound;
        }
        // Minimums dérivés et terme dérivé, sur la fiche du set retenu.
        if let Some(d) = &self.derived {
            let bonus =
                |read: &Stats| relic.map_or(RelicBonus::default(), |(_, p, _)| p.bonus(read));
            let values = d.values(&sheet, &st.mods, &bonus);
            if d.lo.iter().any(|&(i, v)| values[i] < v - EPS) {
                return;
            }
            total += d.score(&values, &values);
        }
        if pass.collect.is_some() {
            let hit = Hit {
                total,
                pos: st.pos,
                idx: st.chosen,
            };
            self.offer(st, hit, pass);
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
        st.best = Some((total, st.chosen, st.pos));
    }

    fn push(&self, st: &mut State, k: usize, c: &Cand, at: usize) {
        for i in 0..8 {
            st.partial[i] += c.stats[i];
        }
        st.value += c.value;
        st.extra += c.extra;
        if c.set != NO_SET {
            st.counts[c.set as usize] += 1;
        }
        st.sets[k] = c.set;
        st.chosen[k] = c.idx;
        st.pos[k] = at as u32;
        if let Some(mods) = self.art_mods_of(c.idx) {
            st.mods = st.mods.plus(mods);
        }
    }
}

/// Branches de tête visées par recherche : assez pour que tous les threads restent occupés
/// jusqu'au bout, même si quelques branches pèsent lourd.
const SPLIT: usize = 1 << 14;

/// Les candidats (triés par objectif décroissant) qu'aucun candidat placé avant eux, du même
/// set, ne domine : objectif au moins égal (hors stats plafonnées, `capped`), au moins autant sur
/// chaque stat de `lo`, au plus autant sur chaque stat de `hi`, et au moins aussi bon selon
/// `more` (effets d'équipement). Un build qui utilise un candidat dominé marche aussi bien
/// avec son dominant : même set (Intangible à part, donc), même Intangible choisi (il ne
/// dépend que des sets), objectif et contraintes au moins aussi bons, et
/// il passe avant dans l'ordre d'exploration.
fn undominated(
    cands: Vec<Cand>,
    lo: &[(usize, f64)],
    hi: &[(usize, f64)],
    capped: &[(usize, f64)],
    more: &dyn Fn(&Cand, &Cand) -> bool,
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
                && more(b, &c)
        });
        if !dominated {
            kept.push(c);
        }
    }
    kept
}
