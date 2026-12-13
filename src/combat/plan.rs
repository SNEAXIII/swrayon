//! Plan de combat : l'encaisseur, les listes de priorités et les séquences de vague du TOML,
//! résolus contre l'équipe et l'étage.

use crate::config::{DEFAULT_LOW_HP, HpState, TeamEntry};
use crate::dungeons::{Enemy, Floor};

/// Cible d'un tour : un allié (indice dans les membres) ou un ennemi (indice dans la vague).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Ally(usize),
    Enemy(usize),
}

/// Condition d'une entrée de priorité, portée par la cible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// `if def_break` : la cible a DEF↓.
    DefBreak,
    /// `if !def_break` : la cible n'a pas DEF↓.
    NoDefBreak,
}

/// Une entrée de liste de priorités : `S<n> [-> <Cible>] [if def_break | if !def_break]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Priority {
    /// Slot du skill, de 1 à 4.
    pub slot: u8,
    /// Cible imposée ; `None` : celle de l'objectif de la vague.
    pub target: Option<PriorityTarget>,
    pub condition: Option<Condition>,
}

/// Cible d'une priorité. Une liste vaut pour toutes les vagues : un ennemi se garde par son nom
/// (et son numéro) et se résout vague par vague, au combat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriorityTarget {
    Ally(usize),
    /// `number` : rang parmi les homonymes de la vague, à partir de 1 ; `None` si le nom est seul.
    Enemy {
        name: String,
        number: Option<usize>,
    },
}

/// Un tour d'une séquence : `Prilea S3 -> Kuhn`, `Sabrina S1 -> Kuhn with Talia low`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedTurn {
    /// Indice du membre qui joue.
    pub actor: usize,
    /// Slot imposé ; `None` : la liste de priorités du membre.
    pub slot: Option<u8>,
    pub target: Target,
    /// PV du lanceur avant le skill : `Low` (PV bas de l'équipe) ou `Full` ; `None` : les PV
    /// simulés.
    pub hp: Option<HpState>,
    /// Suffixe ` no_kill` : le skill ne doit tuer ni sa cible, ni (AoE) aucun ennemi de la vague,
    /// sinon la vague échoue (`Failure::Overkill`).
    pub no_kill: bool,
    /// ` with Talia, Shaina` : les alliés (indices des membres) qui attaquent avec le lanceur
    /// quand son skill a une attaque groupée (`coop.rs`), pour simuler le pire cas. `None` : le
    /// premier allié possible dans l'ordre des membres.
    pub with: Option<Vec<usize>>,
}

/// Le plan d'une vague de l'étage.
#[derive(Debug, Clone, PartialEq)]
pub struct WavePlan {
    /// Numéro de la vague, à partir de 1.
    pub wave: usize,
    pub one_shot: bool,
    /// Indices (dans la vague) des ennemis à tuer : le boss (dernière vague) ou le mini-boss s'il
    /// est dans la vague, sinon tous.
    pub objective: Vec<usize>,
    /// La séquence de tours ; `None` : les listes de priorités décident.
    pub sequence: Option<Vec<PlannedTurn>>,
}

/// Le plan d'une équipe.
#[derive(Debug, Clone, PartialEq)]
pub struct CombatPlan {
    /// Indice (dans les membres) de l'encaisseur.
    pub tank: Option<usize>,
    /// Une liste de priorités par membre (vide : pas de liste).
    pub priorities: Vec<Vec<Priority>>,
    /// Une entrée par vague de l'étage.
    pub waves: Vec<WavePlan>,
    /// PV du lanceur en % de ses PV max pour un tour ` low`.
    pub low_hp: f64,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn member_index(members: &[String], name: &str) -> Option<usize> {
    members.iter().position(|m| same(m, name))
}

/// Sépare un `S<n>` final : `"Prilea S3"` donne `("Prilea", Some(3))`.
fn split_slot(text: &str) -> Result<(&str, Option<u8>), String> {
    let text = text.trim();
    if let Some((head, last)) = text.rsplit_once(' ')
        && let Some(n) = slot_of(last)
    {
        return Ok((head.trim(), Some(n?)));
    }
    match slot_of(text) {
        Some(n) => Ok(("", Some(n?))),
        None => Ok((text, None)),
    }
}

/// `Some` si le mot a la forme `S<chiffres>` ; `Err` si le slot n'est pas de 1 à 4.
fn slot_of(word: &str) -> Option<Result<u8, String>> {
    let digits = word.strip_prefix(['S', 's'])?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(match digits.parse::<u8>() {
        Ok(n @ 1..=4) => Ok(n),
        _ => Err(format!("skill {word} does not exist (S1 to S4)")),
    })
}

/// Sépare les suffixes finaux, dans n'importe quel ordre : un sélecteur de PV (`low`, `full`)
/// et `no_kill`. `"Kuhn low no_kill"` donne `("Kuhn", Some(Low), true)`.
fn split_suffixes(text: &str) -> (&str, Option<HpState>, bool) {
    let mut text = text.trim();
    let (mut hp, mut no_kill) = (None, false);
    while let Some((head, last)) = text.rsplit_once(' ') {
        match last {
            "low" if hp.is_none() => hp = Some(HpState::Low),
            "full" if hp.is_none() => hp = Some(HpState::Full),
            "no_kill" if !no_kill => no_kill = true,
            _ => break,
        }
        text = head.trim();
    }
    (text, hp, no_kill)
}

/// Un ennemi de la vague par son nom : `Kuhn`, `Golem 2`. Refuse un nom ambigu ou inconnu.
fn enemy_in_wave(wave: &[Enemy], text: &str) -> Result<usize, String> {
    let text = text.trim();
    let (name, number) = split_number(text);
    let homonyms: Vec<usize> = wave
        .iter()
        .enumerate()
        .filter(|(_, e)| same(&e.name, name))
        .map(|(i, _)| i)
        .collect();
    match (homonyms.len(), number) {
        (0, _) => match wave.iter().position(|e| same(&e.name, text)) {
            Some(i) => Ok(i),
            None => Err(format!("unknown target \"{text}\"")),
        },
        (1, None) => Ok(homonyms[0]),
        (n, None) => Err(format!(
            "ambiguous target \"{text}\": {n} enemies share this name, write \"{text} 1\" to \"{text} {n}\""
        )),
        (n, Some(k)) if (1..=n).contains(&k) => Ok(homonyms[k - 1]),
        (n, Some(k)) => Err(format!(
            "unknown target \"{text}\": the wave has {n} \"{name}\", not {k}"
        )),
    }
}

/// `"Golem 2"` donne `("Golem", Some(2))`.
fn split_number(text: &str) -> (&str, Option<usize>) {
    match text.rsplit_once(' ') {
        Some((name, n)) => match n.parse::<usize>() {
            Ok(n) => (name.trim(), Some(n)),
            Err(_) => (text, None),
        },
        None => (text, None),
    }
}

/// Une cible de tour : un membre de l'équipe, sinon un ennemi de la vague.
fn turn_target(members: &[String], wave: &[Enemy], text: &str) -> Result<Target, String> {
    match member_index(members, text) {
        Some(i) => Ok(Target::Ally(i)),
        None => enemy_in_wave(wave, text).map(Target::Enemy),
    }
}

fn parse_turn(members: &[String], wave: &[Enemy], text: &str) -> Result<PlannedTurn, String> {
    let (left, right) = text
        .split_once("->")
        .ok_or("a turn needs a target: \"<Monster> [S1-S4] -> <Target>\"")?;
    let (name, slot) = split_slot(left)?;
    let actor =
        member_index(members, name).ok_or_else(|| format!("\"{name}\" is not in the team"))?;
    let (right, hp, no_kill) = split_suffixes(right);
    let (right, with) = match right.split_once(" with ") {
        Some((target, allies)) => (target, Some(parse_with(members, actor, allies)?)),
        None => (right, None),
    };
    let target = turn_target(members, wave, right)?;
    Ok(PlannedTurn {
        actor,
        slot,
        target,
        hp,
        no_kill,
        with,
    })
}

/// `Talia, Shaina` : des membres de l'équipe, autres que le lanceur, sans doublon.
fn parse_with(members: &[String], actor: usize, text: &str) -> Result<Vec<usize>, String> {
    let mut with = Vec::new();
    for name in text.split(',').map(str::trim) {
        let i = member_index(members, name)
            .ok_or_else(|| format!("\"{name}\" (after with) is not in the team"))?;
        if i == actor {
            return Err(format!("{name} cannot attack together with itself"));
        }
        if with.contains(&i) {
            return Err(format!("{name} is written twice after with"));
        }
        with.push(i);
    }
    Ok(with)
}

fn parse_priority(members: &[String], text: &str) -> Result<Priority, String> {
    let (rest, condition) = match text.rsplit_once(" if ") {
        Some((rest, "def_break")) => (rest, Some(Condition::DefBreak)),
        Some((rest, "!def_break")) => (rest, Some(Condition::NoDefBreak)),
        Some((_, other)) => {
            return Err(format!(
                "unknown condition \"{other}\" (def_break or !def_break)"
            ));
        }
        None => (text, None),
    };
    let (skill, target) = match rest.split_once("->") {
        Some((skill, target)) => (skill, Some(target.trim())),
        None => (rest, None),
    };
    let slot = match split_slot(skill)? {
        ("", Some(slot)) => slot,
        _ => return Err("a priority starts with its skill: \"S<n> [-> <Target>]\"".into()),
    };
    let target = target.map(|t| match member_index(members, t) {
        Some(i) => PriorityTarget::Ally(i),
        None => {
            let (name, number) = split_number(t);
            match number {
                Some(_) => PriorityTarget::Enemy {
                    name: name.to_string(),
                    number,
                },
                None => PriorityTarget::Enemy {
                    name: t.to_string(),
                    number: None,
                },
            }
        }
    });
    Ok(Priority {
        slot,
        target,
        condition,
    })
}

/// Lit une entrée de séquence seule, comme [`plan`] : `Prilea S3 -> Kuhn`.
///
/// `wave_enemies` : les ennemis de la vague, pour résoudre la cible.
pub fn parse_turn_entry(
    text: &str,
    members: &[String],
    wave_enemies: &[Enemy],
) -> Result<PlannedTurn, String> {
    parse_turn(members, wave_enemies, text)
}

/// Lit une entrée de liste de priorités seule, comme [`plan`] : `S3 -> Teshar if !def_break`.
///
/// Avec `floor`, une cible ennemie doit être un ennemi de l'étage.
pub fn parse_priority_entry(
    text: &str,
    members: &[String],
    floor: Option<&Floor>,
) -> Result<Priority, String> {
    let p = parse_priority(members, text)?;
    if let Some(PriorityTarget::Enemy { name: enemy, .. }) = &p.target
        && let Some(floor) = floor
        && !floor.waves.iter().flatten().any(|e| same(&e.name, enemy))
    {
        return Err(format!("unknown target \"{enemy}\""));
    }
    Ok(p)
}

fn member_name(members: &[String], i: usize) -> &str {
    members.get(i).map_or("?", String::as_str)
}

/// Écrit un tour comme le parseur le lit : `Prilea S3 -> Kuhn`, `Teshar -> Golem 2`.
///
/// `wave_enemies` : les ennemis de la vague, dont les homonymes sont numérotés comme
/// [`enemy_labels`](super::enemy_labels).
pub fn format_turn(turn: &PlannedTurn, members: &[String], wave_enemies: &[Enemy]) -> String {
    let actor = member_name(members, turn.actor);
    let target = match turn.target {
        Target::Ally(i) => member_name(members, i).to_string(),
        Target::Enemy(i) => super::enemy_labels(wave_enemies.iter().map(|e| e.name.as_str()))
            .get(i)
            .cloned()
            .unwrap_or_else(|| "?".to_string()),
    };
    let hp = match turn.hp {
        Some(HpState::Low) => " low",
        Some(HpState::Full) => " full",
        None => "",
    };
    let no_kill = if turn.no_kill { " no_kill" } else { "" };
    let with = turn.with.as_ref().map_or(String::new(), |w| {
        let names: Vec<&str> = w.iter().map(|&i| member_name(members, i)).collect();
        format!(" with {}", names.join(", "))
    });
    match turn.slot {
        Some(slot) => format!("{actor} S{slot} -> {target}{with}{hp}{no_kill}"),
        None => format!("{actor} -> {target}{with}{hp}{no_kill}"),
    }
}

/// Écrit une entrée de priorité comme le parseur la lit : `S3 -> Teshar if !def_break`.
pub fn format_priority(priority: &Priority, members: &[String]) -> String {
    let mut text = format!("S{}", priority.slot);
    match &priority.target {
        None => {}
        Some(PriorityTarget::Ally(i)) => {
            text.push_str(" -> ");
            text.push_str(member_name(members, *i));
        }
        Some(PriorityTarget::Enemy { name, number }) => {
            text.push_str(" -> ");
            text.push_str(name);
            if let Some(n) = number {
                text.push_str(&format!(" {n}"));
            }
        }
    }
    match priority.condition {
        None => {}
        Some(Condition::DefBreak) => text.push_str(" if def_break"),
        Some(Condition::NoDefBreak) => text.push_str(" if !def_break"),
    }
    text
}

/// Les ennemis à tuer dans la vague `index` (0-based) : le boss pour la dernière, sinon le
/// mini-boss de [`Floor::summary`] s'il y est, sinon tous.
fn objective(floor: &Floor, index: usize) -> Vec<usize> {
    let wave = &floor.waves[index];
    let all = || (0..wave.len()).collect::<Vec<_>>();
    let Some(summary) = floor.summary() else {
        return all();
    };
    let wanted = if index + 1 == floor.waves.len() {
        Some(&summary.boss)
    } else {
        summary.mini_boss.as_ref()
    };
    wanted
        .and_then(|w| wave.iter().position(|e| e == w))
        .map_or_else(all, |i| vec![i])
}

/// Résout les champs `tank`, `script` et `wave` de `entry` en un [`CombatPlan`].
///
/// `members` : les noms des membres, dans l'ordre ; les indices du plan s'y réfèrent (en général
/// `entry.members`). `floor` : l'étage de l'équipe ; sans lui, `waves` reste vide et une
/// `[[team.wave]]` est refusée. Une erreur nomme l'équipe, la vague et l'entrée fautive.
pub fn plan(
    entry: &TeamEntry,
    floor: Option<&Floor>,
    members: &[String],
) -> Result<CombatPlan, String> {
    let team = &entry.name;
    let tank = match &entry.tank {
        Some(name) => Some(
            member_index(members, name)
                .ok_or_else(|| format!("team \"{team}\", tank \"{name}\": not in the team"))?,
        ),
        None => None,
    };

    let mut priorities = vec![Vec::new(); members.len()];
    for (name, list) in &entry.script {
        let at =
            |text: &str, e: &str| format!("team \"{team}\", script {name}, entry \"{text}\": {e}");
        let i = member_index(members, name)
            .ok_or_else(|| format!("team \"{team}\", script {name}: not in the team"))?;
        for text in list {
            let p = parse_priority_entry(text, members, floor).map_err(|e| at(text, &e))?;
            priorities[i].push(p);
        }
    }

    let mut waves = Vec::new();
    if let Some(floor) = floor {
        for (index, enemies) in floor.waves.iter().enumerate() {
            let number = index + 1;
            let found: Vec<_> = entry.wave.iter().filter(|w| w.wave == number).collect();
            if found.len() > 1 {
                return Err(format!("team \"{team}\", wave {number}: declared twice"));
            }
            let sequence = match found.first() {
                Some(w) if !w.turns.is_empty() => Some(
                    w.turns
                        .iter()
                        .map(|text| {
                            parse_turn(members, enemies, text).map_err(|e| {
                                format!("team \"{team}\", wave {number}, entry \"{text}\": {e}")
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                ),
                _ => None,
            };
            waves.push(WavePlan {
                wave: number,
                one_shot: found.first().is_none_or(|w| w.one_shot),
                objective: objective(floor, index),
                sequence,
            });
        }
    }
    for w in &entry.wave {
        if floor.is_none() || w.wave == 0 || w.wave > waves.len() {
            return Err(format!(
                "team \"{team}\", wave {}: not a wave of the dungeon ({})",
                w.wave,
                floor.map_or("no dungeon".to_string(), |f| format!(
                    "{}, {} waves",
                    f.name,
                    f.waves.len()
                ))
            ));
        }
    }
    Ok(CombatPlan {
        tank,
        priorities,
        waves,
        low_hp: entry.low_hp.map_or(DEFAULT_LOW_HP, |p| p.clamp(0.0, 100.0)),
    })
}
