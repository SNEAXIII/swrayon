//! Rapport d'une répartition : une seule structure, affichée en texte et écrite dans
//! `resultat.json`.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::assign::{self, Assignment};
use crate::bestiary::Bestiary;
use crate::config::Team;
use crate::export::{Account, Rune, Stat};
use crate::search::{self, SearchOutcome};
use crate::stats::{self, Fiche, Stats};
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
    /// Stats de fiche, dans l'ordre de `Fiche::ALL`.
    pub stats: [(&'static str, f64); 8],
    pub combat_speed: f64,
    pub ticks: u32,
    pub score: f64,
    /// Entre 0 et 1.
    pub efficiency: f64,
    pub removal_cost: u64,
}

#[derive(Debug, Serialize)]
pub struct RuneReport {
    pub id: u64,
    pub slot: u8,
    pub set: String,
    pub stars: u8,
    pub upgrade: u8,
    pub main: String,
    /// « déjà en place », « pris sur <nom> » ou « libre ».
    pub origin: String,
    pub grind: Option<String>,
    pub gem: Option<String>,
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

// ponytail: valeurs max légendaires à vérifier en jeu (runes anciennes comprises), et
// l'inventaire de meules et de gemmes n'est pas regardé.
/// Meule légendaire : PV/ATK/DEF/SPD seulement.
const GRIND: &[(Stat, f64)] = &[
    (Stat::HpPct, 10.0),
    (Stat::AtkPct, 10.0),
    (Stat::DefPct, 10.0),
    (Stat::Spd, 5.0),
    (Stat::Hp, 550.0),
    (Stat::Atk, 30.0),
    (Stat::Def, 30.0),
];
/// Gemme légendaire.
const GEM: &[(Stat, f64)] = &[
    (Stat::HpPct, 13.0),
    (Stat::AtkPct, 13.0),
    (Stat::DefPct, 13.0),
    (Stat::Spd, 10.0),
    (Stat::Cr, 9.0),
    (Stat::Cd, 10.0),
    (Stat::Res, 11.0),
    (Stat::Acc, 11.0),
    (Stat::Hp, 580.0),
    (Stat::Atk, 40.0),
    (Stat::Def, 40.0),
];

pub fn removal_cost(rune: &Rune) -> u64 {
    REMOVAL_COST[rune.stars.clamp(1, 6) as usize - 1]
}

/// Score d'un seul effet pour ce monstre.
fn gain(m: &crate::export::Monster, weights: &Stats, stat: Stat, value: f64) -> f64 {
    let (f, v) = stats::fiche(m, stat, value);
    let mut delta = [0.0; 8];
    delta[f] = v;
    stats::score_gain(m, &delta, weights)
}

/// La sub qui gagne le plus à être meulée au max légendaire, si une gagne.
pub fn grind_suggestion(
    m: &crate::export::Monster,
    rune: &Rune,
    weights: &Stats,
) -> Option<String> {
    rune.subs
        .iter()
        .filter_map(|s| {
            let max = GRIND.iter().find(|g| g.0 == s.stat)?.1;
            let margin = max - s.grind;
            Some((gain(m, weights, s.stat, margin), s.stat, margin))
        })
        .filter(|c| c.0 > 1e-9)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, stat, margin)| format!("meule {} +{margin}", stat.name()))
}

/// La gemme légendaire qui gagne le plus en remplaçant une sub de PV, d'ATK ou de DEF fixes, de
/// RES ou d'ACC : ni la main stat, ni l'innée, ni une stat déjà sur la rune (sauf regemmer la sub
/// gemmée), et seulement la sub gemmée s'il y en a.
pub fn gem_suggestion(m: &crate::export::Monster, rune: &Rune, weights: &Stats) -> Option<String> {
    let gemmed = rune.subs.iter().position(|s| s.gem);
    let mut best: Option<(f64, usize, Stat, f64)> = None;
    for (k, old) in rune.subs.iter().enumerate() {
        let replaceable = matches!(
            old.stat,
            Stat::Hp | Stat::Atk | Stat::Def | Stat::Res | Stat::Acc
        );
        if !replaceable || gemmed.is_some_and(|g| g != k) {
            continue;
        }
        for &(stat, value) in GEM {
            let taken = stat == rune.main.stat
                || rune.innate.is_some_and(|e| e.stat == stat)
                || rune
                    .subs
                    .iter()
                    .enumerate()
                    .any(|(j, s)| s.stat == stat && !(j == k && s.gem));
            // Slot 1 sans DEF, slot 3 sans ATK, comme les subs.
            let forbidden = match rune.slot {
                1 => matches!(stat, Stat::Def | Stat::DefPct),
                3 => matches!(stat, Stat::Atk | Stat::AtkPct),
                _ => false,
            };
            if taken || forbidden {
                continue;
            }
            let g = gain(m, weights, stat, value) - gain(m, weights, old.stat, old.value);
            if g > 1e-9 && best.is_none_or(|b| g > b.0) {
                best = Some((g, k, stat, value));
            }
        }
    }
    best.map(|(_, k, stat, value)| {
        let old = rune.subs[k];
        format!(
            "gemme {} {} → {} {value}",
            old.stat.name(),
            old.value,
            stat.name()
        )
    })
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
        return format!("minimums incompatibles ensemble : {}", parts.join(", "));
    }
    let parts: Vec<String> = blocking
        .iter()
        .map(|(s, asked, m)| format!("{s} ≥ {} demandé, {} max", min(*asked), max(*m)))
        .collect();
    parts.join(", ")
}

pub fn build(
    account: &Account,
    bestiary: &Bestiary,
    teams: &[Team],
    assignments: &[Assignment],
) -> Report {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let monster = |unit_id: u64| account.monsters.iter().find(|m| m.unit_id == unit_id);
    let name = |unit_id: u64| {
        monster(unit_id)
            .and_then(|m| bestiary.name(m.master_id))
            .map_or_else(|| format!("unit_id {unit_id}"), String::from)
    };
    let group: Vec<u64> = assignments.iter().map(|a| a.unit_id).collect();
    let mut donors: BTreeMap<u64, usize> = BTreeMap::new();

    let mut monsters = Vec::with_capacity(assignments.len());
    for a in assignments {
        let m = monster(a.unit_id).expect("monstre du groupe présent dans l'export");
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
                    Some(o) if o == m.unit_id => "déjà en place".to_string(),
                    Some(o) => {
                        if !group.contains(&o) {
                            cost += removal_cost(r);
                            *donors.entry(o).or_default() += 1;
                        }
                        format!("pris sur {}", name(o))
                    }
                    None => "libre".to_string(),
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
                    grind: grind_suggestion(m, r, weights),
                    gem: gem_suggestion(m, r, weights),
                }
            })
            .collect();

        let joker = search::joker(m, &worn, &a.criteria);
        let fiche = stats::fiche_stats(m, &worn, joker);
        let speed = assign::combat_speed(m, &worn, &a.criteria);
        let active = stats::active_sets(&worn, joker);
        let mut sets: Vec<String> = active
            .iter()
            .map(|&s| stats::set_name(s).unwrap_or("?").to_string())
            .collect();
        if let Some(i) = joker.and_then(|j| active.iter().position(|&s| s == j)) {
            sets[i].push_str(" (Intangible)");
        }
        monsters.push(MonsterReport {
            unit_id: a.unit_id,
            name: a.name.clone(),
            problem: match &a.outcome {
                SearchOutcome::Found { .. } => None,
                SearchOutcome::Impossible { blocking } => {
                    Some(format!("Impossible : {}", impossible_text(blocking)))
                }
                SearchOutcome::NoBuild { reason } => Some(format!("Aucun build : {reason}")),
            },
            runes,
            sets,
            stats: Fiche::ALL.map(|f| (f.name(), fiche[f])),
            combat_speed: speed,
            ticks: stats::ticks(speed),
            score: stats::score(m, &fiche, weights),
            efficiency: stats::efficiency(m, &worn, weights),
            removal_cost: cost,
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
                        .expect("membre d'équipe présent dans la répartition");
                    (m.name.clone(), m.combat_speed as u32)
                })
                .collect();
            TeamReport {
                name: t.name.clone(),
                order: turns::simulate(t, &speeds),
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

/// 125000 → « 125 000 ».
fn mana(n: u64) -> String {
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

pub fn render(report: &Report) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for m in &report.monsters {
        let _ = writeln!(
            out,
            "== {} — score {:.1}, efficacité {:.0} %, coût de retrait {}",
            m.name,
            m.score,
            m.efficiency * 100.0,
            mana(m.removal_cost)
        );
        if let Some(p) = &m.problem {
            let _ = writeln!(out, "   {p} (garde ses runes actuelles)");
        }
        let sets = if m.sets.is_empty() {
            "aucun".to_string()
        } else {
            m.sets.join(", ")
        };
        let _ = writeln!(out, "   Sets : {sets}");
        let stats: Vec<String> = m.stats.iter().map(|(n, v)| format!("{n} {v:.0}")).collect();
        let _ = writeln!(out, "   {}", stats.join(" · "));
        let _ = writeln!(
            out,
            "   Vitesse de combat {:.0} ({} ticks)",
            m.combat_speed.floor(),
            m.ticks
        );
        let width = m
            .runes
            .iter()
            .map(|r| r.origin.chars().count())
            .max()
            .unwrap_or(0);
        for r in &m.runes {
            let tips: Vec<&str> = [&r.grind, &r.gem]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect();
            let _ = writeln!(
                out,
                "   {} {:<11} {}★+{:<2} {:<9} {:<width$}  {}",
                r.slot,
                r.set,
                r.stars,
                r.upgrade,
                r.main,
                r.origin,
                tips.join(" · ")
            );
        }
        out.push('\n');
    }
    for t in &report.teams {
        let turns: Vec<String> = t
            .order
            .turns
            .iter()
            .map(|(tick, name)| format!("{name} ({tick})"))
            .collect();
        let _ = writeln!(out, "== Équipe {}", t.name);
        let _ = writeln!(out, "   Ordre des tours (tick) : {}", turns.join(", "));
        match &t.order.cut {
            Some(cut) => _ = writeln!(out, "   Cut : {cut}"),
            None => out.push_str("   Aucun cut\n"),
        }
        out.push('\n');
    }
    if report.donors.is_empty() {
        out.push_str("Donneurs : aucun\n");
    } else {
        let donors: Vec<String> = report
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
        let _ = writeln!(out, "Donneurs : {}", donors.join(", "));
    }
    let _ = writeln!(out, "Coût de retrait total : {}", mana(report.removal_cost));
    out
}
