//! Le déroulé d'un combat en texte : une ligne par tour, les PV, le verdict de chaque vague.

use std::fmt::Write;

use super::{Fighter, HitLog, Run, Target, TurnLog, WaveStatus};
use crate::dungeons::Floor;

/// Les noms des ennemis d'une vague, les homonymes numérotés de gauche à droite (`Golem 1`,
/// `Golem 2`), comme dans le TOML ; un nom seul reste tel quel.
pub fn enemy_labels<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let names: Vec<&str> = names.into_iter().collect();
    let mut seen: Vec<(&str, usize)> = Vec::new();
    names
        .iter()
        .map(|&n| {
            let total = names.iter().filter(|&&o| o == n).count();
            if total < 2 {
                return n.to_string();
            }
            let rank = match seen.iter_mut().find(|(s, _)| *s == n) {
                Some((_, k)) => {
                    *k += 1;
                    *k
                }
                None => {
                    seen.push((n, 1));
                    1
                }
            };
            format!("{n} {rank}")
        })
        .collect()
}

/// Le texte d'un `Run` : `allies` et `floor` donnent les noms des PV de chaque tour.
pub fn render(run: &Run, allies: &[Fighter], floor: &Floor) -> String {
    let mut out = String::new();
    for a in allies {
        for (slot, level, max) in a.skills_not_max() {
            let _ = writeln!(
                out,
                "Alert: {} S{slot} is level {level}/{max} in the export: simulated at max",
                a.name
            );
        }
    }
    for w in &run.waves {
        let verdict = match &w.status {
            WaveStatus::Cleared => "cleared".to_string(),
            WaveStatus::Failed(f) => format!("FAILED: {f}"),
            WaveStatus::NotComputed => "not computed (no sequence)".to_string(),
        };
        let _ = writeln!(out, "Wave {}: {verdict}", w.wave);
        if !w.margins.is_empty() {
            let _ = writeln!(
                out,
                "  Damage margin (average rolls, ±1 standard deviation): {}",
                super::margins_text(&w.margins)
            );
        }
        let foes: Vec<String> = enemy_labels(
            w.wave
                .checked_sub(1)
                .and_then(|i| floor.waves.get(i))
                .map(|v| v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>())
                .unwrap_or_default(),
        );
        let name = |t: Target| match t {
            Target::Ally(i) => allies.get(i).map_or("?", |a| a.name.as_str()).to_string(),
            Target::Enemy(i) => foes.get(i).map_or("?", String::as_str).to_string(),
        };
        for t in &w.turns {
            turn(&mut out, t, allies, &foes, &name);
        }
        for warning in &w.warnings {
            let _ = writeln!(out, "  Warning: {warning}");
        }
    }
    out
}

fn turn(
    out: &mut String,
    t: &TurnLog,
    allies: &[Fighter],
    foes: &[String],
    name: &dyn Fn(Target) -> String,
) {
    let skill = match (t.slot, &t.skill) {
        (Some(s), Some(n)) => format!("S{s} {n}"),
        (None, Some(n)) => n.clone(),
        _ => "no attack".to_string(),
    };
    let target = t
        .target
        .map_or(String::new(), |x| format!(" -> {}", name(x)));
    let _ = writeln!(out, "  [{:>4}] {} {skill}{target}", t.tick, name(t.actor));
    for h in &t.hits {
        let _ = writeln!(out, "         {}", hit(h, name));
    }
    for c in &t.together {
        for h in &c.hits {
            let _ = writeln!(
                out,
                "         with {} ({}): {}",
                c.ally_name,
                c.skill,
                hit(h, name)
            );
        }
    }
    if let Some(p) = &t.passive {
        for h in &p.hits {
            let _ = writeln!(out, "         passive {}: {}", p.skill, hit(h, name));
        }
    }
    let applied: Vec<String> = t
        .applied
        .iter()
        .map(|e| format!("{} on {} ({}t)", e.kind.label(), name(e.holder), e.turns))
        .chain(
            t.atb
                .iter()
                .map(|a| format!("+{}% bar on {}", a.percent, name(a.holder))),
        )
        .collect();
    if !applied.is_empty() {
        let _ = writeln!(out, "         effects: {}", applied.join(", "));
    }
    for w in &t.warnings {
        let _ = writeln!(out, "         Warning: {w}");
    }
    let hp = |names: &mut dyn Iterator<Item = &str>, hps: &[u32]| {
        names
            .zip(hps)
            .map(|(n, hp)| format!("{n} {hp}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = writeln!(
        out,
        "         HP: {} | {}",
        hp(&mut allies.iter().map(|a| a.name.as_str()), &t.allies_hp),
        hp(&mut foes.iter().map(String::as_str), &t.enemies_hp)
    );
}

fn hit(h: &HitLog, name: &dyn Fn(Target) -> String) -> String {
    let mut text = format!("{} takes {}", name(h.target), h.damage);
    if h.hits.len() > 1 {
        let each: Vec<String> = h.hits.iter().map(u32::to_string).collect();
        let _ = write!(text, " ({})", each.join(" + "));
    }
    if h.crit {
        text.push_str(" (crit)");
    }
    if h.glancing {
        text.push_str(" (glancing)");
    }
    if let Some(alert) = &h.alert {
        let _ = write!(text, " [{alert}]");
    }
    let _ = write!(text, ", {} HP left", h.hp_left);
    text
}
