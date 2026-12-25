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
/// - PV, ATK et DEF = fiche (mains d'équipement comprises) + base × `combat_pct` (tours du compte,
///   guilde, lead, posés par `config::resolve` ; sets d'équipe **portés** par l'équipe, à la place
///   des sets imposés que `resolve` compte) + bonus de la relique en place, ou de
///   celle du build du rapport (`combat_stats`) ; CD = fiche + `cd_points` ; vitesse =
///   `stats::combat_speed` avec le bonus du compte et du lead ; CR = fiche + CR du lead de
///   l'équipe ; ACC et RES = fiche (le moteur ajoute les passifs de précision de l'équipe).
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
    // Les builds du rapport, et les runes que chaque membre porte : en place, ou celles du build.
    let builds: Vec<Option<&MonsterReport>> = members
        .iter()
        .map(|t| report.map(|r| built(r, &team.name, t)).transpose())
        .collect::<Result<_, _>>()?;
    let worn: Vec<Vec<&Rune>> = members
        .iter()
        .zip(&builds)
        .map(|(t, b)| match b {
            None => account
                .runes
                .iter()
                .filter(|r| r.owner == Some(t.monster.unit_id))
                .collect(),
            Some(b) => b
                .runes
                .iter()
                .filter_map(|x| account.runes.iter().find(|r| r.id == x.id))
                .collect(),
        })
        .collect();
    let shift = team_sets_shift(&members, &worn);
    members
        .iter()
        .zip(&entry.members)
        .zip(builds.into_iter().zip(&worn))
        .enumerate()
        .map(|(position, ((t, name), (b, runes)))| {
            let m = &t.monster;
            let member = Member {
                name,
                position,
                lead_cr: lead_cr[position],
            };
            let mut c = t.criteria.clone();
            for (p, add) in c.derived.combat_pct.iter_mut().zip(shift) {
                *p += add;
            }
            let Some(r) = b else {
                return Ok(fighter(t, &member, runes, &c, skills));
            };
            let sheet: Stats = std::array::from_fn(|i| r.stats[i].1);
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

/// Ce que les sets d'équipe **portés** (`worn`, les runes de chaque membre) changent au bonus
/// de `combat_pct` que `config::resolve` a posé d'après les sets **imposés** : à ajouter à
/// chaque membre (PV, ATK, DEF, en % de la base). Un set imposé mais pas porté (runes en place)
/// est retiré, un set porté sans être demandé est ajouté.
fn team_sets_shift(members: &[&ResolvedMonster], worn: &[Vec<&Rune>]) -> [f64; 3] {
    let active: Vec<Vec<u8>> = worn
        .iter()
        .map(|runes| stats::active_sets(runes, stats::intangible_set(runes)))
        .collect();
    let imposed: Vec<Vec<u8>> = members
        .iter()
        .map(|t| config::imposed_team_sets(&t.criteria.sets))
        .collect();
    let have = config::team_sets_pct(active.iter().map(Vec::as_slice));
    let asked = config::team_sets_pct(imposed.iter().map(Vec::as_slice));
    std::array::from_fn(|k| have[k] - asked[k])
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
        accuracy: sheet[Sheet::Acc],
        resistance: sheet[Sheet::Res],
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
