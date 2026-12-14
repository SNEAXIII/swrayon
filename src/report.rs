//! Rapport d'une répartition : une seule structure, affichée en texte et écrite dans
//! `result.json`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;

use crate::assign::{self, Assignment};
use crate::bestiary::Bestiary;
use crate::config::{self, Team};
use crate::derived::Derived;
use crate::export::{Account, Monster, Rune, Stat};
use crate::gear::{self, Artifact, DmgMods, Loadout, Relic, RelicBonus};
use crate::search::{self, BuildCriteria, SearchOutcome};
use crate::skills::Skills;
use crate::stats::{self, Sheet, Stats};
use crate::turns::{self, TurnOrder};

#[derive(Debug, Serialize)]
pub struct Report {
    /// Dans l'ordre de traitement (priorité).
    pub monsters: Vec<MonsterReport>,
    /// Ordre des tours de chaque équipe, dans l'ordre du fichier.
    pub teams: Vec<TeamReport>,
    pub donors: Vec<Donor>,
    /// Coût de retrait de toutes les pièces à retirer, chacune une fois (une pièce partagée par
    /// deux équipes en preset compte une fois, à l'inverse de la somme des monstres).
    pub removal_cost: u64,
    /// Le calcul a été arrêté (limite de temps ou bouton Stop) : « run stopped after 10 min: not
    /// proven optimal ». Posé par `compute` ; chaque monstre touché porte `MonsterReport::stopped`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TeamReport {
    pub name: String,
    #[serde(flatten)]
    pub order: TurnOrder,
    /// Avec les runes en place (`run` seulement).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<TurnOrder>,
    /// Contrainte de kill : ce que la simulation reproche aux builds retenus d'une équipe
    /// vérifiée (`Assignment::kill`), « wave 2: missing 4 210 damage on Kuhn » ; omis si l'étage
    /// est nettoyé ou si l'équipe n'est pas vérifiée.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kill: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MonsterReport {
    pub unit_id: u64,
    pub name: String,
    /// L'équipe de ce build : un monstre de plusieurs équipes a un build par équipe. `None` hors
    /// équipe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// `None` si un build est trouvé ; sinon la raison, et le monstre garde ses runes libres.
    pub problem: Option<String>,
    /// Le calcul a été arrêté avant ou pendant sa recherche : son build n'est pas prouvé
    /// optimal (`Assignment::stopped`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// Triées par slot.
    pub runes: Vec<RuneReport>,
    /// Sets activés, une entrée par activation ; « Rage (Intangible) » pour celui que complète
    /// l'Intangible.
    pub sets: Vec<String>,
    /// Stats de fiche, dans l'ordre de `Sheet::ALL`.
    pub stats: [(&'static str, f64); 8],
    /// Stats totales en combat, sans buffs, dans le même ordre (`combat_totals`).
    pub combat: [(&'static str, f64); 8],
    pub combat_speed: f64,
    pub ticks: u32,
    pub score: f64,
    /// Entre 0 et 1.
    pub efficiency: f64,
    pub removal_cost: u64,
    /// Avec les runes en place (`run` seulement).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Before>,
    /// Stats dérivées que ses critères utilisent (minimum ou poids), en stats de combat.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub derived: Vec<DerivedReport>,
    /// `cap_acc` : sa précision face à la RES max des ennemis du donjon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<Accuracy>,
    /// Artefacts du build, par slot.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<ArtifactReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relic: Option<RelicReport>,
    /// Skills sous leur niveau max dans l'export, « S3 3/4 » : le simulateur les joue au max.
    /// Vide tant que `note_skills_not_max` n'a pas lu le cache des skills.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills_not_max: Vec<String>,
    /// Builds proposés (`proposals` > 1) : le premier est le build affecté.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<ProposalReport>,
}

/// Un artefact d'un build.
#[derive(Debug, Clone, Serialize)]
pub struct ArtifactReport {
    pub id: u64,
    /// 1 élément, 2 archétype.
    pub slot: u8,
    /// Son élément ou son archétype : « Fire », « Attack ».
    pub kind: String,
    pub rank: u8,
    /// Rareté d'origine, celle que le jeu affiche (`Artifact::natural_rank`).
    pub natural_rank: u8,
    pub level: u8,
    /// « HP 1500 », vide sans main.
    pub main: String,
    /// Les effets qui comptent dans le score du build : « CD S3 +6% ».
    pub effects: Vec<String>,
    pub origin: Origin,
    /// Mana pour le retirer de son porteur (`gear::removal_cost` de son rang), s'il est pris à
    /// un autre monstre ; 0 sinon.
    pub removal_cost: u64,
}

/// La relique d'un build.
#[derive(Debug, Clone, Serialize)]
pub struct RelicReport {
    pub id: u64,
    /// Famille et stat lue : « Valiant (SPD) ».
    pub name: String,
    pub level: u8,
    /// « ATK% 20 », vide sans main.
    pub main: String,
    /// Ce que donne sa propriété sur ce build : « ATK +12% », « none ».
    pub bonus: String,
    /// Déjà gravée sur ce monstre.
    pub engraved: bool,
}

/// Un build proposé.
#[derive(Debug, Clone, Serialize)]
pub struct ProposalReport {
    pub score: f64,
    /// `DMG`, si le monstre a un skill de dégâts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dmg: Option<f64>,
    pub ehp: f64,
    pub runes: Vec<u64>,
    pub artifacts: Vec<ArtifactReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relic: Option<RelicReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DerivedReport {
    /// `DMG`, `EHP` ou `EHP_D`.
    pub name: &'static str,
    /// Le skill de `DMG` : « S3 Dark Force ».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    pub value: f64,
}

/// ACC capée = RES max du donjon − 15 : au-delà, la précision ne sert plus.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Accuracy {
    pub boss_res: f64,
    pub capped_at: f64,
    /// Précision en combat : fiche plus `passive`.
    pub acc: f64,
    /// Précision d'un passif de l'équipe (Shaina) ; 0 sans.
    pub passive: f64,
}

/// Un monstre avec ses runes en place, évaluées aux critères de son build.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Before {
    pub stats: [(&'static str, f64); 8],
    /// Mêmes stats dérivées que `MonsterReport::derived`, dans le même ordre.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub derived: Vec<f64>,
    pub score: f64,
    pub combat_speed: f64,
    pub ticks: u32,
}

#[derive(Debug, Serialize)]
pub struct RuneReport {
    pub id: u64,
    pub slot: u8,
    pub set: String,
    pub stars: u8,
    pub upgrade: u8,
    pub main: String,
    pub origin: Origin,
    pub grind: Option<String>,
}

/// D'où vient une rune du build.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Déjà sur le monstre.
    Equipped,
    /// Dans l'inventaire.
    Free,
    /// Prise sur un autre monstre.
    TakenFrom { unit_id: u64, name: String },
}

impl Origin {
    /// « already equipped », « free », « taken from Bravo ».
    pub fn text(&self) -> String {
        match self {
            Origin::Equipped => "already equipped".to_string(),
            Origin::Free => "free".to_string(),
            Origin::TakenFrom { name, .. } => format!("taken from {name}"),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Donor {
    pub unit_id: u64,
    pub name: String,
    pub runes: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub artifacts: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Mana pour retirer un artefact, selon son rang (0 pour un rang inconnu).
// ponytail: rang actuel (`rank`, 5 pour tout artefact à +15), pas la rareté d'origine
// (`natural_rank`) ; on ne sait pas laquelle des deux fixe le coût en jeu.
fn artifact_cost(a: &Artifact) -> u64 {
    gear::removal_cost(a.rank).map_or(0, u64::from)
}

/// D'où vient une pièce portée par `owner` dans l'export, pour le monstre `unit_id`.
fn origin_of(owner: Option<u64>, unit_id: u64, name: &dyn Fn(u64) -> String) -> Origin {
    match owner {
        Some(o) if o == unit_id => Origin::Equipped,
        Some(o) => Origin::TakenFrom {
            unit_id: o,
            name: name(o),
        },
        None => Origin::Free,
    }
}

/// Un nombre sans décimale inutile : 6 → « 6 », 5.5 → « 5.5 ».
fn number(v: f64) -> String {
    format!("{}", (v * 100.0).round() / 100.0)
}

/// Les effets de `art` qui comptent dans le score : un poids écrit (`artifact_weights`), ou un
/// effet que `DMG` lit quand `DMG` compte (poids ou minimum) : sans lui, `DMG` baisse. `c` est
/// évalué sur `loadout` (`search::with_loadout`), `sheet` et `speed` sont ceux du build.
fn useful_effects(
    m: &Monster,
    art: &Artifact,
    loadout: &Loadout,
    c: &BuildCriteria,
    sheet: &Stats,
    speed: f64,
) -> Vec<String> {
    let d = &c.derived;
    let dmg_counts = c.gear.dmg.is_some() || d.used(Derived::Dmg);
    let relic = |read: &Stats| {
        d.gear
            .relic
            .map_or(RelicBonus::default(), |p| p.bonus(read))
    };
    let dmg = |l: &Loadout| d.values_with(m, sheet, speed, &DmgMods::of(l), &relic)[0];
    let full = dmg(loadout);
    let mut out = Vec::new();
    for (i, &(id, v)) in art.effects.iter().enumerate() {
        let named = c.gear.named.iter().any(|&(n, w)| n == id && w != 0.0);
        let counts = named
            || dmg_counts && {
                let mut without = art.clone();
                without.effects.remove(i);
                let mut l: Loadout = *loadout;
                for slot in &mut l.artifacts {
                    if slot.is_some_and(|a| a.id == art.id) {
                        *slot = Some(&without);
                    }
                }
                dmg(&l) < full - 1e-9
            };
        if counts {
            let name = gear::effect_name(id).unwrap_or("?");
            out.push(format!("{name} +{}%", number(v)));
        }
    }
    out
}

/// « Fire » pour un artefact d'élément, « Attack » pour un artefact d'archétype.
pub fn artifact_kind(a: &Artifact) -> String {
    if a.slot == 1 {
        return config::element_name(a.element).to_string();
    }
    match a.archetype {
        1 => "Attack",
        2 => "Defense",
        3 => "HP",
        4 => "Support",
        _ => "?",
    }
    .to_string()
}

/// Les artefacts et la relique d'un build, `c` évalué sur `loadout`.
fn gear_reports(
    m: &Monster,
    loadout: &Loadout,
    c: &BuildCriteria,
    sheet: &Stats,
    speed: f64,
    name: &dyn Fn(u64) -> String,
) -> (Vec<ArtifactReport>, Option<RelicReport>) {
    let artifacts = loadout
        .artifacts
        .iter()
        .flatten()
        .map(|art| {
            let origin = origin_of(art.owner, m.unit_id, name);
            let removal_cost = match origin {
                Origin::TakenFrom { .. } => artifact_cost(art),
                _ => 0,
            };
            ArtifactReport {
                id: art.id,
                slot: art.slot,
                kind: artifact_kind(art),
                rank: art.rank,
                natural_rank: art.natural_rank,
                level: art.level,
                main: art.main.map_or(String::new(), |(s, v)| {
                    format!("{} {}", s.name(), number(v))
                }),
                effects: useful_effects(m, art, loadout, c, sheet, speed),
                origin,
                removal_cost,
            }
        })
        .collect();
    let relic = loadout.relic.map(|r| {
        let bonus = c.derived.combat_stats(m, sheet, speed).relic;
        relic_report(m, r, &bonus)
    });
    (artifacts, relic)
}

fn relic_report(m: &Monster, r: &Relic, bonus: &RelicBonus) -> RelicReport {
    let parts: Vec<String> = [
        ("HP", bonus.hp_pct),
        ("ATK", bonus.atk_pct),
        ("DEF", bonus.def_pct),
        ("DMG", bonus.dmg_pct),
        ("damage taken −", bonus.reduction),
    ]
    .into_iter()
    .filter(|(_, v)| *v > 0.0)
    .map(|(n, v)| match n.strip_suffix('−') {
        Some(n) => format!("{n}−{}%", number(v)),
        None => format!("{n} +{}%", number(v)),
    })
    .collect();
    RelicReport {
        id: r.id,
        name: format!("{:?} ({})", r.family, r.stat.sheet().name()),
        level: r.upgrade,
        main: r.main.map_or(String::new(), |(s, v)| {
            format!("{} {}", s.name(), number(v))
        }),
        bonus: if parts.is_empty() {
            "none".to_string()
        } else {
            parts.join(", ")
        },
        engraved: r.engraved.contains(&m.unit_id),
    }
}

impl ArtifactReport {
    /// « Artifact 1 (Fire, Legend) HP 1500 · CD S3 +6% · taken from Bravo (removal 30 000) ».
    pub fn text(&self) -> String {
        let main = if self.main.is_empty() {
            String::new()
        } else {
            format!(" {}", self.main)
        };
        let effects = if self.effects.is_empty() {
            String::new()
        } else {
            format!(" · {}", self.effects.join(", "))
        };
        let cost = if self.removal_cost > 0 {
            format!(" (removal {})", mana(self.removal_cost))
        } else {
            String::new()
        };
        format!(
            "Artifact {} ({}, {}){main}{effects} · {}{cost}",
            self.slot,
            self.kind,
            gear::rank_name(self.natural_rank),
            self.origin.text()
        )
    }
}

impl RelicReport {
    /// « Relic Valiant (SPD) +15: ATK% 20 · bonus ATK +12% · engraved ».
    pub fn text(&self) -> String {
        let main = if self.main.is_empty() {
            String::new()
        } else {
            format!(" {} ·", self.main)
        };
        format!(
            "Relic {} +{}:{main} bonus {} · {}",
            self.name,
            self.level,
            self.bonus,
            if self.engraved {
                "engraved"
            } else {
                "not engraved"
            }
        )
    }
}

impl ProposalReport {
    /// « score 85.3 · DMG 18000 · EHP 30000 · Fire Legend HP 1500, Attack Hero ATK 100 ».
    pub fn text(&self) -> String {
        let dmg = self.dmg.map_or(String::new(), |v| format!(" · DMG {v:.0}"));
        let artifacts: Vec<String> = self
            .artifacts
            .iter()
            .map(|a| {
                let rank = gear::rank_name(a.natural_rank);
                format!("{} {rank} {} ({})", a.kind, a.main, a.origin.text())
            })
            .collect();
        let artifacts = if artifacts.is_empty() {
            "no artifact".to_string()
        } else {
            artifacts.join(", ")
        };
        format!(
            "score {:.1}{dmg} · EHP {:.0} · {artifacts}",
            self.score, self.ehp
        )
    }
}

// ponytail: table à vérifier en jeu.
/// Mana pour retirer une rune, par étoiles (1★ à 6★).
const REMOVAL_COST: [u64; 6] = [1_000, 2_500, 5_000, 10_000, 25_000, 50_000];

pub fn removal_cost(rune: &Rune) -> u64 {
    REMOVAL_COST[rune.stars.clamp(1, 6) as usize - 1]
}

/// Score d'un seul effet pour ce monstre.
fn gain(m: &crate::export::Monster, weights: &Stats, stat: Stat, value: f64) -> f64 {
    let (f, v) = stats::effect_points(m, stat, value);
    let mut delta = [0.0; 8];
    delta[f] = v;
    stats::score_gain(m, &delta, weights)
}

/// La sub qui gagne le plus à être meulée au max légendaire, si une gagne.
// ponytail: valeur max de la meule, tirage aléatoire et speed tunes ignorés (tâche 0e).
pub fn grind_suggestion(
    m: &crate::export::Monster,
    rune: &Rune,
    weights: &Stats,
) -> Option<String> {
    rune.subs
        .iter()
        .filter_map(|s| {
            // ponytail: max légendaire, même sur une rune antique ; l'inventaire n'est pas regardé.
            let max = crate::coherence::grind_range(s.stat)?.max;
            let margin = max - s.grind;
            Some((gain(m, weights, s.stat, margin), s.stat, margin))
        })
        .filter(|c| c.0 > 1e-9)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, stat, margin)| format!("grind {} +{margin}", stat.name()))
}

/// « SPD ≥ 287 demandé, 279 max », ou les minimums qui ne tiennent pas ensemble.
pub fn impossible_text(blocking: &[(&str, f64, f64)]) -> String {
    let max = |v: f64| (v + 1e-9).floor();
    let min = |v: f64| (v - 1e-9).ceil();
    if blocking.iter().all(|b| b.2 >= b.1 - 1e-9) {
        let parts: Vec<String> = blocking
            .iter()
            .map(|(s, asked, m)| format!("{s} ≥ {} (max {})", min(*asked), max(*m)))
            .collect();
        return format!("minimums incompatible together: {}", parts.join(", "));
    }
    let parts: Vec<String> = blocking
        .iter()
        .map(|(s, asked, m)| format!("{s} ≥ {} requested, {} max", min(*asked), max(*m)))
        .collect();
    parts.join(", ")
}

/// Le nom d'un monstre du compte dans le bestiaire, ou « unit_id 123 ».
fn unit_name(account: &Account, bestiary: &Bestiary, unit_id: u64) -> String {
    account
        .monsters
        .iter()
        .find(|m| m.unit_id == unit_id)
        .and_then(|m| bestiary.name(m.master_id))
        .map_or_else(|| format!("unit_id {unit_id}"), String::from)
}

pub fn build(
    account: &Account,
    bestiary: &Bestiary,
    teams: &[Team],
    assignments: &[Assignment],
) -> Report {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let monster = |unit_id: u64| account.monsters.iter().find(|m| m.unit_id == unit_id);
    let name = |unit_id: u64| unit_name(account, bestiary, unit_id);
    // Une rune prise à un monstre du groupe se paie quand il la perd, pas deux fois.
    // Une équipe en preset paie comme la couche physique : prendre une rune portée par un autre
    // monstre coûte, preset compris (vérifié en jeu le 2026-12-13).
    // ponytail: une pièce partagée par deux équipes en preset est payée une fois, même si passer
    // d'un preset à l'autre la fait changer de monstre ; une rune qu'un membre garde dans un
    // build et cède dans un autre n'est comptée nulle part.
    let group: Vec<u64> = assignments.iter().map(|a| a.unit_id).collect();
    // (runes, artefacts) pris à chaque donneur, par id : une pièce partagée par deux équipes en
    // preset compte une fois.
    let mut donors: BTreeMap<u64, (BTreeSet<u64>, BTreeSet<u64>)> = BTreeMap::new();
    // Les pièces payées (artefact ?, id) et leur coût, pour le total sans doublon.
    let mut charged: HashMap<(bool, u64), u64> = HashMap::new();

    let mut monsters = Vec::with_capacity(assignments.len());
    // L'équipe (index) de chaque entrée de `monsters`.
    let mut team_of: Vec<Option<usize>> = Vec::with_capacity(assignments.len());
    for a in assignments {
        let m = monster(a.unit_id).expect("group monster present in the export");
        let weights = &a.criteria.weights;
        let mut worn: Vec<&Rune> = a.runes.iter().map(|id| by_id[id]).collect();
        worn.sort_by_key(|r| r.slot);

        // Ses runes actuelles qu'il perd, plus celles prises à un donneur.
        let mut cost: u64 = 0;
        let mut charge = |artifact: bool, id: u64, c: u64| {
            cost += c;
            charged.insert((artifact, id), c);
        };
        for r in account
            .runes
            .iter()
            .filter(|r| r.owner == Some(m.unit_id) && !a.runes.contains(&r.id))
        {
            charge(false, r.id, removal_cost(r));
        }
        let runes = worn
            .iter()
            .map(|r| {
                let origin = match r.owner {
                    Some(o) if o == m.unit_id => Origin::Equipped,
                    Some(o) => {
                        if !group.contains(&o) {
                            charge(false, r.id, removal_cost(r));
                            donors.entry(o).or_default().0.insert(r.id);
                        }
                        Origin::TakenFrom {
                            unit_id: o,
                            name: name(o),
                        }
                    }
                    None => Origin::Free,
                };
                let main = stats::projected_main(r);
                RuneReport {
                    id: r.id,
                    slot: r.slot,
                    set: stats::set_name(r.set_id).unwrap_or("?").to_string(),
                    stars: r.stars,
                    upgrade: r.upgrade,
                    main: format!("{} {}", main.stat.name(), main.value),
                    origin,
                    // ponytail: gemmes coupées tant que le tirage aléatoire et les speed tunes
                    // ne sont pas gérés (tâche 0e).
                    grind: grind_suggestion(m, r, weights),
                }
            })
            .collect();

        let joker = stats::intangible_set(&worn);
        // Les critères sont évalués sur l'équipement de l'assignation (`DerivedCriteria::gear`).
        let sheet = a
            .criteria
            .derived
            .gear
            .apply(stats::sheet_stats(m, &worn, joker));
        let loadout = assign::loadout(account, a);
        let speed = assign::combat_speed(m, &worn, &a.criteria);
        let active = stats::active_sets(&worn, joker);
        let mut sets: Vec<String> = active
            .iter()
            .map(|&s| stats::set_name(s).unwrap_or("?").to_string())
            .collect();
        if let Some(i) = joker.and_then(|j| active.iter().position(|&s| s == j)) {
            sets[i].push_str(" (Intangible)");
        }
        let d = &a.criteria.derived;
        let values = d.values(m, &sheet, speed);
        let derived = Derived::ALL
            .into_iter()
            // Un poids DMG est devenu des poids de fiche : DMG s'affiche dès qu'il a un skill.
            .filter(|&k| d.used(k) || (k == Derived::Dmg && !d.uses.is_empty()))
            .map(|k| DerivedReport {
                name: k.name(),
                skill: (k == Derived::Dmg).then(|| d.uses_label()).flatten(),
                value: values[k as usize],
            })
            .collect();
        let (artifacts, relic) = gear_reports(m, &loadout, &a.criteria, &sheet, speed, &name);
        // Ses artefacts actuels qu'il perd, plus ceux pris à un donneur.
        for x in account
            .artifacts
            .iter()
            .filter(|x| x.owner == Some(m.unit_id) && !x.intangible)
            .filter(|x| !a.artifacts.contains(&x.id))
        {
            charge(true, x.id, artifact_cost(x));
        }
        for art in &artifacts {
            if let Origin::TakenFrom { unit_id: o, .. } = art.origin
                && !group.contains(&o)
            {
                charge(true, art.id, art.removal_cost);
                donors.entry(o).or_default().1.insert(art.id);
            }
        }
        let proposals = a
            .proposals
            .iter()
            .map(|b| {
                let runes: Vec<&Rune> = b.runes.iter().map(|id| by_id[id]).collect();
                let loadout = assign::build_loadout(account, b);
                let c = search::with_loadout(m, &loadout, &a.criteria);
                let joker = stats::intangible_set(&runes);
                let sheet = c.derived.gear.apply(stats::sheet_stats(m, &runes, joker));
                let speed = assign::combat_speed(m, &runes, &c);
                let values = c.derived.values(m, &sheet, speed);
                let (artifacts, relic) = gear_reports(m, &loadout, &c, &sheet, speed, &name);
                ProposalReport {
                    score: search::build_score(m, &runes, &loadout, &a.criteria),
                    dmg: (!c.derived.uses.is_empty()).then_some(values[Derived::Dmg as usize]),
                    ehp: values[Derived::Ehp as usize],
                    runes: b.runes.to_vec(),
                    artifacts,
                    relic,
                }
            })
            .collect();
        let accuracy = d.boss_res.map(|res| Accuracy {
            boss_res: res,
            capped_at: (res - 15.0).max(0.0),
            acc: sheet[Sheet::Acc] + d.acc_passive,
            passive: d.acc_passive,
        });
        team_of.push(a.team);
        monsters.push(MonsterReport {
            unit_id: a.unit_id,
            name: a.name.clone(),
            team: a.team.and_then(|ti| teams.get(ti)).map(|t| t.name.clone()),
            problem: match &a.outcome {
                SearchOutcome::Found { .. } => None,
                SearchOutcome::Impossible { blocking } => {
                    Some(format!("Impossible: {}", impossible_text(blocking)))
                }
                SearchOutcome::NoBuild { reason } => Some(format!("No build: {reason}")),
            },
            stopped: a.stopped,
            runes,
            sets,
            stats: Sheet::ALL.map(|f| (f.name(), sheet[f])),
            combat: combat_totals(m, d, &sheet, speed),
            combat_speed: speed,
            ticks: stats::ticks(speed),
            score: search::build_score(m, &worn, &loadout, &a.criteria),
            efficiency: stats::efficiency(m, &worn, weights),
            removal_cost: cost,
            before: None,
            derived,
            accuracy,
            artifacts,
            relic,
            skills_not_max: Vec::new(),
            proposals,
        });
    }

    let mut donors: Vec<Donor> = donors
        .into_iter()
        .map(|(unit_id, (runes, artifacts))| Donor {
            unit_id,
            name: name(unit_id),
            runes: runes.len(),
            artifacts: artifacts.len(),
        })
        .collect();
    donors.sort_by(|a, b| {
        b.runes
            .cmp(&a.runes)
            .then(b.artifacts.cmp(&a.artifacts))
            .then_with(|| a.name.cmp(&b.name))
    });
    let teams = teams
        .iter()
        .enumerate()
        .map(|(ti, t)| {
            let speeds: Vec<(String, u32)> = t
                .members
                .iter()
                .map(|&u| {
                    // Le build de l'équipe, sinon celui du monstre hors d'une équipe.
                    let of = |team: Option<usize>| {
                        monsters
                            .iter()
                            .zip(&team_of)
                            .find(|(m, t)| m.unit_id == u && **t == team)
                            .map(|(m, _)| m)
                    };
                    let m = of(Some(ti))
                        .or_else(|| of(None))
                        .expect("team member present in the assignment");
                    (m.name.clone(), m.combat_speed as u32)
                })
                .collect();
            TeamReport {
                name: t.name.clone(),
                order: turns::simulate(t, &speeds),
                before: None,
                kill: assignments
                    .iter()
                    .filter(|a| a.team == Some(ti))
                    .find_map(|a| a.kill.clone()),
            }
        })
        .collect();
    Report {
        removal_cost: charged.values().sum(),
        stopped: None,
        monsters,
        teams,
        donors,
    }
}

/// `build` sur `after`, avec l'état avant : `before` (les runes en place, `assign::current`)
/// évalué aux critères du build de chacun, pour que les scores se comparent.
pub fn build_compared(
    account: &Account,
    bestiary: &Bestiary,
    teams: &[Team],
    before: &[Assignment],
    after: &[Assignment],
) -> Report {
    let before: Vec<Assignment> = before
        .iter()
        .map(|b| {
            let mut b = b.clone();
            if let Some(a) = after
                .iter()
                .find(|a| a.unit_id == b.unit_id && a.team == b.team)
            {
                // Les critères du build, sur l'équipement d'avant.
                let gear = b.criteria.derived.gear;
                b.criteria = a.criteria.clone();
                b.criteria.derived.gear = gear;
            }
            b
        })
        .collect();
    let old = build(account, bestiary, teams, &before);
    let mut report = build(account, bestiary, teams, after);
    for m in &mut report.monsters {
        m.before = old
            .monsters
            .iter()
            .find(|o| o.unit_id == m.unit_id && o.team == m.team)
            .map(|o| Before {
                stats: o.stats,
                derived: o.derived.iter().map(|d| d.value).collect(),
                score: o.score,
                combat_speed: o.combat_speed,
                ticks: o.ticks,
            });
    }
    for (t, o) in report.teams.iter_mut().zip(old.teams) {
        t.before = Some(o.order);
    }
    report
}

/// Remplit `MonsterReport::skills_not_max` depuis le cache des skills et l'export (le rapport
/// ne les lit pas lui-même).
pub fn note_skills_not_max(report: &mut Report, account: &Account, skills: &Skills) {
    for m in &mut report.monsters {
        if let Some(unit) = account.monsters.iter().find(|u| u.unit_id == m.unit_id) {
            m.skills_not_max = skills.not_max(&unit.skills);
        }
    }
}

/// Les stats totales en combat, sans buffs, sur les bonus que l'optimiseur compte : PV, ATK et DEF
/// avec tours, guilde, lead, sets d'équipe et relique (`DerivedCriteria::combat_stats`), la
/// vitesse de combat (tours, lead, Swift), le CR et le CD du lead et des tours, l'ACC des passifs
/// de l'équipe.
// ponytail: les leads de RES et d'ACC ne sont pas lus (`config::apply_lead`), ni les sets
// Accuracy et Tolerance (`stats::SETS`) : RES de fiche, ACC de fiche plus passifs.
fn combat_totals(
    m: &Monster,
    d: &crate::derived::DerivedCriteria,
    sheet: &Stats,
    speed: f64,
) -> [(&'static str, f64); 8] {
    let c = d.combat_stats(m, sheet, speed);
    Sheet::ALL.map(|f| {
        let v = match f {
            Sheet::Hp => c.hp,
            Sheet::Atk => c.atk,
            Sheet::Def => c.def,
            Sheet::Spd => speed.floor(),
            Sheet::Cr => sheet[f] + d.lead_cr,
            Sheet::Cd => sheet[f] + d.cd_points,
            Sheet::Acc => sheet[f] + d.acc_passive,
            Sheet::Res => sheet[f],
        };
        (f.name(), v)
    })
}

/// « 12906 → 14142 (+1236) », sur les valeurs arrondies.
fn change(before: f64, after: f64) -> String {
    let (b, a) = (before.round(), after.round());
    let d = a - b;
    let sign = if d < 0.0 { '−' } else { '+' };
    format!("{b} → {a} ({sign}{})", d.abs())
}

/// 125000 → « 125 000 ».
pub fn mana(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Les lignes du rapport, partagées entre `render` et la GUI.
impl MonsterReport {
    /// Les runes en place, si elles changent quelque chose.
    fn changed(&self) -> Option<&Before> {
        self.before
            .as_ref()
            .filter(|b| b.stats != self.stats || b.combat_speed != self.combat_speed)
    }

    /// « DMG (S3 Dark Force) 18000 → 20621 (+2621) · EHP 31790 », ou `None` sans stat dérivée.
    pub fn derived_text(&self) -> Option<String> {
        if self.derived.is_empty() {
            return None;
        }
        let parts: Vec<String> = self
            .derived
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let name = match &d.skill {
                    Some(s) => format!("{} ({s})", d.name),
                    None => d.name.to_string(),
                };
                match self.changed().and_then(|b| b.derived.get(i)) {
                    Some(&old) => format!("{name} {}", change(old, d.value)),
                    None => format!("{name} {:.0}", d.value),
                }
            })
            .collect();
        Some(parts.join(" · "))
    }

    /// « Précision : RES max du donjon 69 %, capée à 54 %, ACC 60 % : capé » (ou « manque 6 % »).
    pub fn accuracy_text(&self) -> Option<String> {
        self.accuracy.as_ref().map(|a| {
            let status = if a.acc >= a.capped_at - 1e-9 {
                "capped".to_string()
            } else {
                format!("{:.0} % short", a.capped_at - a.acc)
            };
            let passive = if a.passive > 0.0 {
                format!(" ({:.0} % + {:.0} % passive)", a.acc - a.passive, a.passive)
            } else {
                String::new()
            };
            format!(
                "Accuracy: dungeon max RES {:.0} %, capped at {:.0} %, ACC {:.0} %{passive}: \
                 {status}",
                a.boss_res, a.capped_at, a.acc
            )
        })
    }

    /// « Nom — score 10.0 → 12.5, efficacité 80 %, coût de retrait 125 000 ».
    pub fn title(&self) -> String {
        let name = match &self.team {
            Some(team) => format!("{} [{team}]", self.name),
            None => self.name.clone(),
        };
        if self.problem.is_some() {
            return format!("{name} — NO BUILD");
        }
        let score = match (&self.before, self.changed()) {
            (_, Some(b)) => format!("score {:.1} → {:.1}", b.score, self.score),
            (Some(_), None) => format!("unchanged, score {:.1}", self.score),
            (None, None) => format!("score {:.1}", self.score),
        };
        format!(
            "{name} — {score}, efficiency {:.0} %, removal cost {}",
            self.efficiency * 100.0,
            mana(self.removal_cost)
        )
    }

    pub fn sets_text(&self) -> String {
        if self.sets.is_empty() {
            "none".to_string()
        } else {
            self.sets.join(", ")
        }
    }

    /// Les 8 stats de fiche, avant → après si elles ont changé.
    fn stats_text(&self) -> String {
        let stats: Vec<String> = match self.changed() {
            Some(b) => b
                .stats
                .iter()
                .zip(&self.stats)
                .map(|((n, old), (_, v))| format!("{n} {}", change(*old, *v)))
                .collect(),
            None => self
                .stats
                .iter()
                .map(|(n, v)| format!("{n} {v:.0}"))
                .collect(),
        };
        stats.join(" · ")
    }

    /// « In combat: HP 30000 · ATK 2500 · … ».
    fn combat_text(&self) -> String {
        let stats: Vec<String> = self
            .combat
            .iter()
            .map(|(n, v)| format!("{n} {v:.0}"))
            .collect();
        format!("In combat: {}", stats.join(" · "))
    }

    /// « Vitesse de combat 280 → 291 (26 → 25 ticks) ».
    fn speed_text(&self) -> String {
        match self.changed() {
            Some(b) => format!(
                "Combat speed {:.0} → {:.0} ({} → {} ticks)",
                b.combat_speed.floor(),
                self.combat_speed.floor(),
                b.ticks,
                self.ticks
            ),
            None => format!(
                "Combat speed {:.0} ({} ticks)",
                self.combat_speed.floor(),
                self.ticks
            ),
        }
    }
}

/// « Nom (1), Ennemi 1 (200) (2), … ».
pub fn turns_text(order: &TurnOrder) -> String {
    let turns: Vec<String> = order
        .turns
        .iter()
        .map(|(tick, name)| format!("{name} ({tick})"))
        .collect();
    turns.join(", ")
}

impl Report {
    /// Les monstres sans build (`problem`), de l'équipe `team` ou de toutes (`None`).
    pub fn missing_builds<'a>(
        &'a self,
        team: Option<&'a str>,
    ) -> impl Iterator<Item = &'a MonsterReport> + 'a {
        self.monsters.iter().filter(move |m| {
            m.problem.is_some() && team.is_none_or(|t| m.team.as_deref() == Some(t))
        })
    }

    /// « aucun », ou « Nom (2 runes, 1 artifact), … ».
    pub fn donors_text(&self) -> String {
        if self.donors.is_empty() {
            return "none".to_string();
        }
        let count = |n: usize, what: &str| match n {
            0 => None,
            1 => Some(format!("1 {what}")),
            n => Some(format!("{n} {what}s")),
        };
        let donors: Vec<String> = self
            .donors
            .iter()
            .map(|d| {
                let parts: Vec<String> = [count(d.runes, "rune"), count(d.artifacts, "artifact")]
                    .into_iter()
                    .flatten()
                    .collect();
                format!("{} ({})", d.name, parts.join(", "))
            })
            .collect();
        donors.join(", ")
    }

    /// « +12.3 » : la somme des gains de score, si le rapport compare avant et après.
    pub fn score_gain_text(&self) -> Option<String> {
        if !self.monsters.iter().any(|m| m.before.is_some()) {
            return None;
        }
        let gain: f64 = self
            .monsters
            .iter()
            .filter_map(|m| m.before.as_ref().map(|b| m.score - b.score))
            .sum();
        let sign = if gain < 0.0 { '−' } else { '+' };
        Some(format!("{sign}{:.1}", gain.abs()))
    }
}

pub fn render(report: &Report) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    if let Some(stopped) = &report.stopped {
        let _ = writeln!(out, "Warning: {stopped}\n");
    }
    for m in &report.monsters {
        let _ = writeln!(out, "== {}", m.title());
        if let Some(p) = &m.problem {
            let _ = writeln!(out, "   {p} (keeps its current runes)");
        }
        if m.stopped && m.problem.is_none() {
            let _ = writeln!(out, "   Search stopped: not proven optimal");
        }
        let _ = writeln!(out, "   Sets: {}", m.sets_text());
        let _ = writeln!(out, "   {}", m.stats_text());
        let _ = writeln!(out, "   {}", m.speed_text());
        let _ = writeln!(out, "   {}", m.combat_text());
        for line in [m.derived_text(), m.accuracy_text()].into_iter().flatten() {
            let _ = writeln!(out, "   {line}");
        }
        let width = m
            .runes
            .iter()
            .map(|r| r.origin.text().chars().count())
            .max()
            .unwrap_or(0);
        for r in &m.runes {
            let tips = r.grind.as_deref().unwrap_or("");
            let _ = writeln!(
                out,
                "   {} {:<11} {}★+{:<2} {:<9} {:<width$}  {}",
                r.slot,
                r.set,
                r.stars,
                r.upgrade,
                r.main,
                r.origin.text(),
                tips
            );
        }
        for a in &m.artifacts {
            let _ = writeln!(out, "   {}", a.text());
        }
        if let Some(r) = &m.relic {
            let _ = writeln!(out, "   {}", r.text());
        }
        if !m.skills_not_max.is_empty() {
            let _ = writeln!(
                out,
                "   Skills below max level (simulated at max): {}",
                m.skills_not_max.join(", ")
            );
        }
        if !m.proposals.is_empty() {
            let _ = writeln!(out, "   Proposals:");
            for (i, p) in m.proposals.iter().enumerate() {
                let _ = writeln!(out, "     {}. {}", i + 1, p.text());
            }
        }
        out.push('\n');
    }
    for t in &report.teams {
        let _ = writeln!(out, "== Team {}", t.name);
        let order = |out: &mut String, order: &TurnOrder, when: &str| {
            let _ = writeln!(out, "   Turn order{when} (tick): {}", turns_text(order));
            match &order.cut {
                Some(cut) => _ = writeln!(out, "   Cut{when}: {cut}"),
                None => _ = writeln!(out, "   No cut{when}"),
            }
        };
        match &t.before {
            Some(b) => {
                order(&mut out, b, " before");
                order(&mut out, &t.order, " after");
            }
            None => order(&mut out, &t.order, ""),
        }
        if let Some(kill) = &t.kill {
            let _ = writeln!(out, "   Floor not cleared: {kill}");
        }
        out.push('\n');
    }
    let _ = writeln!(out, "Donors: {}", report.donors_text());
    if let Some(gain) = report.score_gain_text() {
        let _ = writeln!(out, "Total score gain: {gain}");
    }
    let _ = writeln!(out, "Total removal cost: {}", mana(report.removal_cost));
    out
}
