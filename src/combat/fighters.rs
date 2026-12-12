//! Les combattants alliés : stats de combat d'une équipe, depuis les runes en place de l'export
//! ou depuis le build d'un rapport.

use super::Fighter;
use crate::bestiary::Bestiary;
use crate::config::{self, Config, ResolvedMonster, TeamEntry};
use crate::export::{Account, Rune};
use crate::gear::RelicBonus;
use crate::report::Report;
use crate::skills::Skills;
use crate::stats::{self, Sheet, Stats};

/// Les combattants de l'équipe `entry`, dans l'ordre de ses membres (le même que celui de
/// `combat::plan`, à qui `entry.members` sert de noms).
///
/// - `report: None` : les runes en place dans l'export ; `Some` : la fiche du build du rapport
///   (l'équipe doit y figurer, sinon une erreur).
/// - PV, ATK et DEF = fiche (mains d'équipement comprises) + base × `combat_pct` (tours, guilde,
///   lead, sets Fight, déjà posés par `config::resolve`) + bonus de relique
///   (`combat_stats`) ; CD = fiche + `cd_points` ; vitesse = `stats::combat_speed` avec le bonus du
///   compte et du lead ; CR = fiche + CR du lead de l'équipe.
/// - Le buff « Hausse ATK » du TOML (`atk_buff`) n'est pas compté : le moteur le pose en effet.
/// - Les skills sont ceux de l'export, avec leur **niveau réel** : le cooldown se lit à ce niveau,
///   alors que les dégâts se calculent au niveau max, comme `DMG` (`Attack::new`). Un id absent
///   du cache est ignoré.
/// - Avec un rapport, un membre dont le build n'a pas été trouvé (`problem`) est une erreur.
/// - Le nom d'un combattant est celui écrit dans `entry.members`.
// ponytail: seul le lead de l'équipe compte pour le CR ; un lead de raid d'une autre équipe
// n'est pas vu.
pub fn fighters(
    config: &Config,
    entry: &TeamEntry,
    account: &Account,
    bestiary: &Bestiary,
    skills: &Skills,
    report: Option<&Report>,
) -> Result<Vec<Fighter>, String> {
    let team = config
        .teams
        .iter()
        .find(|t| t.name == entry.name)
        .ok_or_else(|| format!("team {} is not in the resolved configuration", entry.name))?;
    let members: Vec<&ResolvedMonster> = team
        .members
        .iter()
        .map(|id| {
            config
                .targets
                .iter()
                .find(|t| t.monster.unit_id == *id)
                .ok_or_else(|| format!("unit {id} is not a [[monster]]"))
        })
        .collect::<Result<_, _>>()?;
    let lead_cr = lead_cr(entry, &members, bestiary);
    members
        .iter()
        .zip(&entry.members)
        .enumerate()
        .map(|(position, (t, name))| {
            let m = &t.monster;
            let sheet = sheet(account, t, report)?;
            let c = &t.criteria;
            let d = &c.derived;
            let speed = stats::combat_speed(m, &sheet, c.spd_bonus_pct);
            // ponytail: le rapport ne porte pas encore la relique du build (tâches 7 et 9) :
            // avec un rapport, aucune propriété de relique plutôt que celle en place.
            let combat = match report {
                Some(_) => d.combat_stats_with(m, &sheet, speed, &|_| RelicBonus::default()),
                None => d.combat_stats(m, &sheet, speed),
            };
            let hp = combat.hp.floor() as u32;
            Ok(Fighter {
                name: name.trim().to_string(),
                position,
                element: config::element_name(m.element).to_string(),
                max_hp: hp,
                hp,
                atk: combat.atk.floor() as u32,
                def: combat.def.floor() as u32,
                speed: speed as u32,
                crit_rate: sheet[Sheet::Cr] + lead_cr[position],
                crit_dmg: sheet[Sheet::Cd] + d.cd_points,
                skills: m
                    .skills
                    .iter()
                    .filter_map(|&(id, level)| Some((skills.get(id)?.clone(), level)))
                    .collect(),
            })
        })
        .collect()
}

/// La fiche d'un membre : celle du rapport, ou celle de ses runes en place.
fn sheet(account: &Account, t: &ResolvedMonster, report: Option<&Report>) -> Result<Stats, String> {
    let m = &t.monster;
    match report {
        Some(report) => {
            let r = report
                .monsters
                .iter()
                .find(|r| r.unit_id == m.unit_id)
                .ok_or_else(|| format!("{} is not in the report", t.name))?;
            if let Some(problem) = &r.problem {
                return Err(format!("{} has no build: {problem}", t.name));
            }
            Ok(std::array::from_fn(|i| r.stats[i].1))
        }
        None => {
            let worn: Vec<&Rune> = account
                .runes
                .iter()
                .filter(|r| r.owner == Some(m.unit_id))
                .collect();
            Ok(t.criteria
                .derived
                .gear
                .apply(stats::sheet_with_intangible(m, &worn)))
        }
    }
}

/// Le CR que le lead de l'équipe donne à chaque membre.
fn lead_cr(entry: &TeamEntry, members: &[&ResolvedMonster], bestiary: &Bestiary) -> Vec<f64> {
    let lead = entry.lead.as_deref().and_then(|name| {
        let i = entry
            .members
            .iter()
            .position(|m| m.trim().eq_ignore_ascii_case(name.trim()))?;
        bestiary.lead(members.get(i)?.monster.master_id)
    });
    members
        .iter()
        .map(|t| {
            lead.map_or(0.0, |l| {
                config::lead_pct(l, entry.content, t.monster.element, Sheet::Cr)
            })
        })
        .collect()
}
