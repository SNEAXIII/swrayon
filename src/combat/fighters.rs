//! Les combattants alliés : stats de combat d'une équipe, depuis les runes en place de l'export
//! ou depuis le build d'un rapport.

use super::{Fighter, FighterGear};
use crate::bestiary::Bestiary;
use crate::config::{self, Config, ResolvedMonster, TeamEntry};
use crate::derived::CombatStats;
use crate::export::{Account, Rune};
use crate::gear::{DmgMods, Loadout, RelicBonus, RelicProperty};
use crate::report::{MonsterReport, Report};
use crate::search::BuildCriteria;
use crate::skills::Skills;
use crate::stats::{self, Sheet, Stats};

/// Les combattants de l'équipe `entry`, dans l'ordre de ses membres (le même que celui de
/// `combat::plan`, à qui `entry.members` sert de noms).
///
/// - `report: None` : les runes en place dans l'export ; `Some` : la fiche du build du rapport
///   pour (équipe, `unit_id`) (l'équipe doit y figurer, sinon une erreur).
/// - PV, ATK et DEF = fiche (mains d'équipement comprises) + base × `combat_pct` (tours, guilde,
///   lead, sets Fight, déjà posés par `config::resolve`) + bonus de la relique en place, ou de
///   celle du build du rapport (`combat_stats`) ; CD = fiche + `cd_points` ; vitesse =
///   `stats::combat_speed` avec le bonus du compte et du lead ; CR = fiche + CR du lead de
///   l'équipe.
/// - Chaque combattant porte les effets de ses artefacts (`DmgMods`) et le bonus de sa relique
///   (`Fighter::gear`) : ceux de l'export, ou ceux du build du rapport (retrouvés par id dans
///   `account`).
/// - Le buff « Hausse ATK » du TOML (`atk_buff`) n'est pas compté : le moteur le pose en effet.
/// - Les skills sont ceux de l'export, avec leur niveau réel (`Fighter::skills_not_max` liste ceux
///   sous le max), mais le moteur les joue tous **au niveau max**, cooldown et dégâts, comme
///   `DMG` (`Attack::new`). Un id absent du cache est ignoré.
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
    let (ti, members, lead_cr) = team_members(config, entry, bestiary)?;
    let team = &config.teams[ti];
    members
        .iter()
        .zip(&entry.members)
        .enumerate()
        .map(|(position, (t, name))| {
            let m = &t.monster;
            let Some(r) = report.map(|r| built(r, &team.name, t)).transpose()? else {
                let worn: Vec<&Rune> = account
                    .runes
                    .iter()
                    .filter(|r| r.owner == Some(m.unit_id))
                    .collect();
                let member = Member {
                    name,
                    position,
                    lead_cr: lead_cr[position],
                };
                return Ok(fighter(t, &member, &worn, &t.criteria, skills));
            };
            let sheet: Stats = std::array::from_fn(|i| r.stats[i].1);
            let c = &t.criteria;
            let d = &c.derived;
            let speed = stats::combat_speed(m, &sheet, c.spd_bonus_pct);
            // La relique du build, retrouvée dans le compte.
            let relic = r
                .relic
                .as_ref()
                .and_then(|x| account.relics.iter().find(|y| y.id == x.id))
                .map(RelicProperty::of);
            let bonus = |read: &Stats| relic.map_or(RelicBonus::default(), |p| p.bonus(read));
            let loadout = Loadout {
                artifacts: std::array::from_fn(|i| {
                    let id = r.artifacts.get(i)?.id;
                    account.artifacts.iter().find(|a| a.id == id)
                }),
                relic: None,
            };
            let combat = d.combat_stats_with(m, &sheet, speed, &bonus);
            let member = Member {
                name,
                position,
                lead_cr: lead_cr[position],
            };
            Ok(assemble(
                t,
                &member,
                &sheet,
                combat,
                DmgMods::of(&loadout),
                skills,
            ))
        })
        .collect()
}

/// Un membre d'équipe tel que le plan le voit : son nom écrit, sa position et le CR que le lead
/// lui donne.
#[derive(Debug, Clone, Copy)]
pub struct Member<'n> {
    pub name: &'n str,
    pub position: usize,
    pub lead_cr: f64,
}

/// Le combattant d'un membre `t` portant `runes`, avec les critères `c` évalués sur son
/// équipement (`DerivedCriteria::gear` : celui d'une `Assignment`, ou celui en place pour
/// `t.criteria`) : comme [`fighters`] sans rapport, mais sur n'importe quel build. C'est ce que
/// le solveur simule (contrainte de kill).
pub fn fighter(
    t: &ResolvedMonster,
    member: &Member,
    runes: &[&Rune],
    c: &BuildCriteria,
    skills: &Skills,
) -> Fighter {
    let m = &t.monster;
    let d = &c.derived;
    let sheet = d.gear.apply(stats::sheet_with_intangible(m, runes));
    let speed = stats::combat_speed(m, &sheet, c.spd_bonus_pct);
    let combat = d.combat_stats(m, &sheet, speed);
    assemble(t, member, &sheet, combat, d.gear.mods, skills)
}

/// Le combattant depuis sa fiche (mains d'équipement comprises), ses stats de combat et les
/// effets de ses artefacts : la vitesse vient de la fiche, le CR du lead de `member`.
pub fn assemble(
    t: &ResolvedMonster,
    member: &Member,
    sheet: &Stats,
    combat: CombatStats,
    mods: DmgMods,
    skills: &Skills,
) -> Fighter {
    let m = &t.monster;
    let c = &t.criteria;
    let hp = combat.hp.floor() as u32;
    Fighter {
        name: member.name.trim().to_string(),
        position: member.position,
        element: config::element_name(m.element).to_string(),
        max_hp: hp,
        hp,
        atk: combat.atk.floor() as u32,
        def: combat.def.floor() as u32,
        speed: stats::combat_speed(m, sheet, c.spd_bonus_pct) as u32,
        crit_rate: sheet[Sheet::Cr] + member.lead_cr,
        crit_dmg: sheet[Sheet::Cd] + c.derived.cd_points,
        skills: m
            .skills
            .iter()
            .filter_map(|&(id, level)| Some((skills.get(id)?.clone(), level)))
            .collect(),
        gear: FighterGear {
            mods,
            relic: combat.relic,
        },
        master_id: m.master_id,
    }
}

/// L'équipe `entry` dans `config` : son index dans `Config::teams`, la cible de chaque membre
/// (copie de cette équipe), dans l'ordre de `entry.members`, et le CR que le lead donne à chacun.
pub fn team_members<'c>(
    config: &'c Config,
    entry: &TeamEntry,
    bestiary: &Bestiary,
) -> Result<(usize, Vec<&'c ResolvedMonster>, Vec<f64>), String> {
    let (ti, team) = config
        .teams
        .iter()
        .enumerate()
        .find(|(_, t)| t.name == entry.name)
        .ok_or_else(|| format!("team {} is not in the resolved configuration", entry.name))?;
    let members: Vec<&ResolvedMonster> = team
        .members
        .iter()
        .map(|id| {
            config
                .targets
                .iter()
                .find(|t| t.team == Some(ti) && t.monster.unit_id == *id)
                .ok_or_else(|| format!("unit {id} is not a [[monster]]"))
        })
        .collect::<Result<_, _>>()?;
    let lead_cr = lead_cr(entry, &members, bestiary);
    Ok((ti, members, lead_cr))
}

/// Le build d'un membre dans le rapport, pour (équipe, `unit_id`) ; une erreur s'il n'y est pas ou
/// n'a pas de build.
fn built<'r>(
    report: &'r Report,
    team: &str,
    t: &ResolvedMonster,
) -> Result<&'r MonsterReport, String> {
    let r = report
        .monsters
        .iter()
        .find(|r| r.unit_id == t.monster.unit_id && r.team.as_deref() == Some(team))
        .ok_or_else(|| format!("{} is not in the report", t.name))?;
    match &r.problem {
        Some(problem) => Err(format!("{} has no build: {problem}", t.name)),
        None => Ok(r),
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
