//! Rapport d'une répartition : une seule structure, affichée en texte et écrite dans
//! `result.json`.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::assign::{self, Assignment};
use crate::bestiary::Bestiary;
use crate::config::Team;
use crate::derived::Derived;
use crate::export::{Account, Rune, Stat};
use crate::search::{self, SearchOutcome};
use crate::stats::{self, Sheet, Stats};
use crate::turns::{self, TurnOrder};

#[derive(Debug, Serialize)]
pub struct Report {
    /// Dans l'ordre de traitement (priorité).
    pub monsters: Vec<MonsterReport>,
    /// Ordre des tours de chaque équipe, dans l'ordre du fichier.
    pub teams: Vec<TeamReport>,
    pub donors: Vec<Donor>,
    /// Somme des coûts de retrait des monstres.
    pub removal_cost: u64,
}

#[derive(Debug, Serialize)]
pub struct TeamReport {
    pub name: String,
    #[serde(flatten)]
    pub order: TurnOrder,
    /// Avec les runes en place (`run` seulement).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<TurnOrder>,
}

#[derive(Debug, Serialize)]
pub struct MonsterReport {
    pub unit_id: u64,
    pub name: String,
    /// `None` si un build est trouvé ; sinon la raison, et le monstre garde ses runes libres.
    pub problem: Option<String>,
    /// Triées par slot.
    pub runes: Vec<RuneReport>,
    /// Sets activés, une entrée par activation ; « Rage (Intangible) » pour celui que complète
    /// l'Intangible.
    pub sets: Vec<String>,
    /// Stats de fiche, dans l'ordre de `Sheet::ALL`.
    pub stats: [(&'static str, f64); 8],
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
    pub acc: f64,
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
    let group: Vec<u64> = assignments.iter().map(|a| a.unit_id).collect();
    let mut donors: BTreeMap<u64, usize> = BTreeMap::new();

    let mut monsters = Vec::with_capacity(assignments.len());
    for a in assignments {
        let m = monster(a.unit_id).expect("group monster present in the export");
        let weights = &a.criteria.weights;
        let mut worn: Vec<&Rune> = a.runes.iter().map(|id| by_id[id]).collect();
        worn.sort_by_key(|r| r.slot);

        // Ses runes actuelles qu'il perd, plus celles prises à un donneur.
        let mut cost: u64 = account
            .runes
            .iter()
            .filter(|r| r.owner == Some(m.unit_id) && !a.runes.contains(&r.id))
            .map(removal_cost)
            .sum();
        let runes = worn
            .iter()
            .map(|r| {
                let origin = match r.owner {
                    Some(o) if o == m.unit_id => Origin::Equipped,
                    Some(o) => {
                        if !group.contains(&o) {
                            cost += removal_cost(r);
                            *donors.entry(o).or_default() += 1;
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
        let accuracy = d.boss_res.map(|res| Accuracy {
            boss_res: res,
            capped_at: (res - 15.0).max(0.0),
            acc: sheet[Sheet::Acc],
        });
        monsters.push(MonsterReport {
            unit_id: a.unit_id,
            name: a.name.clone(),
            problem: match &a.outcome {
                SearchOutcome::Found { .. } => None,
                SearchOutcome::Impossible { blocking } => {
                    Some(format!("Impossible: {}", impossible_text(blocking)))
                }
                SearchOutcome::NoBuild { reason } => Some(format!("No build: {reason}")),
            },
            runes,
            sets,
            stats: Sheet::ALL.map(|f| (f.name(), sheet[f])),
            combat_speed: speed,
            ticks: stats::ticks(speed),
            score: search::build_score(m, &worn, &loadout, &a.criteria),
            efficiency: stats::efficiency(m, &worn, weights),
            removal_cost: cost,
            before: None,
            derived,
            accuracy,
        });
    }

    let mut donors: Vec<Donor> = donors
        .into_iter()
        .map(|(unit_id, runes)| Donor {
            unit_id,
            name: name(unit_id),
            runes,
        })
        .collect();
    donors.sort_by(|a, b| b.runes.cmp(&a.runes).then_with(|| a.name.cmp(&b.name)));
    let teams = teams
        .iter()
        .map(|t| {
            let speeds: Vec<(String, u32)> = t
                .members
                .iter()
                .map(|&u| {
                    let m = monsters
                        .iter()
                        .find(|m| m.unit_id == u)
                        .expect("team member present in the assignment");
                    (m.name.clone(), m.combat_speed as u32)
                })
                .collect();
            TeamReport {
                name: t.name.clone(),
                order: turns::simulate(t, &speeds),
                before: None,
            }
        })
        .collect();
    Report {
        removal_cost: monsters.iter().map(|m| m.removal_cost).sum(),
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
            if let Some(a) = after.iter().find(|a| a.unit_id == b.unit_id) {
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
            .find(|o| o.unit_id == m.unit_id)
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
            format!(
                "Accuracy: dungeon max RES {:.0} %, capped at {:.0} %, ACC {:.0} %: {status}",
                a.boss_res, a.capped_at, a.acc
            )
        })
    }

    /// « Nom — score 10.0 → 12.5, efficacité 80 %, coût de retrait 125 000 ».
    pub fn title(&self) -> String {
        let score = match (&self.before, self.changed()) {
            (_, Some(b)) => format!("score {:.1} → {:.1}", b.score, self.score),
            (Some(_), None) => format!("unchanged, score {:.1}", self.score),
            (None, None) => format!("score {:.1}", self.score),
        };
        format!(
            "{} — {score}, efficiency {:.0} %, removal cost {}",
            self.name,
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
    /// « aucun », ou « Nom (2 runes), … ».
    pub fn donors_text(&self) -> String {
        if self.donors.is_empty() {
            return "none".to_string();
        }
        let donors: Vec<String> = self
            .donors
            .iter()
            .map(|d| {
                format!(
                    "{} ({} rune{})",
                    d.name,
                    d.runes,
                    if d.runes > 1 { "s" } else { "" }
                )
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
    for m in &report.monsters {
        let _ = writeln!(out, "== {}", m.title());
        if let Some(p) = &m.problem {
            let _ = writeln!(out, "   {p} (keeps its current runes)");
        }
        let _ = writeln!(out, "   Sets: {}", m.sets_text());
        let _ = writeln!(out, "   {}", m.stats_text());
        let _ = writeln!(out, "   {}", m.speed_text());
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
        out.push('\n');
    }
    let _ = writeln!(out, "Donors: {}", report.donors_text());
    if let Some(gain) = report.score_gain_text() {
        let _ = writeln!(out, "Total score gain: {gain}");
    }
    let _ = writeln!(out, "Total removal cost: {}", mana(report.removal_cost));
    out
}
