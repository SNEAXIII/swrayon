use eframe::egui;
use swrayon::config::{self, Content, DamageTarget, TeamEntry};
use swrayon::dungeons::Dungeons;

use crate::App;
use crate::monsters::optional_field;

const RED: egui::Color32 = egui::Color32::RED;
/// Choix de la droite d'un speed tune quand c'est une vitesse de combat fixe.
const FIXED: &str = "fixed speed";
/// Valeur proposée pour une nouvelle vitesse fixe ou un nouvel ennemi.
const DEFAULT_SPEED: u32 = 100;

pub fn ui(ui: &mut egui::Ui, app: &mut App) {
    if ui.button("Add a team").clicked() {
        let name = format!("team {}", app.criteria.teams.len() + 1);
        app.criteria.teams.push(TeamEntry {
            name,
            ..TeamEntry::default()
        });
    }
    // Les `[[monstre]]` déclarés, un nom par doublon.
    let mut declared: Vec<String> = Vec::new();
    for m in &app.criteria.monsters {
        let name = m.name.trim();
        if !name.is_empty() && !declared.iter().any(|d| d.eq_ignore_ascii_case(name)) {
            declared.push(name.to_string());
        }
    }
    // (index de l'équipe, membre, nom de l'équipe), pour griser les membres d'une autre équipe.
    let taken: Vec<(usize, String, String)> = app
        .criteria
        .teams
        .iter()
        .enumerate()
        .flat_map(|(ti, t)| {
            t.members
                .iter()
                .map(move |m| (ti, m.trim().to_string(), t.name.clone()))
        })
        .collect();
    let dungeons = app.dungeons.as_ref();
    let mut removed = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (ti, team) in app.criteria.teams.iter_mut().enumerate() {
            let title = if team.name.trim().is_empty() {
                "(no name)".to_string()
            } else {
                team.name.clone()
            };
            ui.push_id(ti, |ui| {
                egui::CollapsingHeader::new(title)
                    .id_salt("team")
                    .default_open(true)
                    .show(ui, |ui| {
                        if ui.button("Remove the team").clicked() {
                            removed = Some(ti);
                        }
                        let elsewhere = |name: &str| {
                            taken
                                .iter()
                                .find(|(t, m, _)| *t != ti && m.eq_ignore_ascii_case(name))
                                .map(|(_, _, team)| team.as_str())
                        };
                        editor(ui, team, &declared, &elsewhere, dungeons);
                    });
            });
        }
    });
    if let Some(ti) = removed {
        app.criteria.teams.remove(ti);
    }
}

fn editor<'a>(
    ui: &mut egui::Ui,
    t: &mut TeamEntry,
    declared: &[String],
    elsewhere: &dyn Fn(&str) -> Option<&'a str>,
    dungeons: Option<&Dungeons>,
) {
    egui::Grid::new("identity").num_columns(2).show(ui, |ui| {
        ui.label("Name:");
        ui.text_edit_singleline(&mut t.name);
        ui.end_row();
        ui.label("Content:");
        egui::ComboBox::from_id_salt("content")
            .selected_text(content_text(t.content))
            .show_ui(ui, |ui| {
                for c in [
                    Content::Dungeon,
                    Content::Arena,
                    Content::Guild,
                    Content::General,
                    Content::Raid,
                ] {
                    ui.selectable_value(&mut t.content, c, content_text(c));
                }
            });
        ui.end_row();
        ui.label("Lead:");
        egui::ComboBox::from_id_salt("lead")
            .selected_text(t.lead.as_deref().unwrap_or("none"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut t.lead, None, "none");
                for m in &t.members {
                    ui.selectable_value(&mut t.lead, Some(m.clone()), m);
                }
            });
        ui.end_row();
        ui.label("Dungeon:");
        match dungeons {
            Some(d) => {
                egui::ComboBox::from_id_salt("dungeon")
                    .selected_text(t.dungeon.as_deref().unwrap_or("none"))
                    .height(400.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut t.dungeon, None, "none");
                        for f in &d.0 {
                            ui.selectable_value(&mut t.dungeon, Some(f.name.clone()), &f.name);
                        }
                    });
            }
            None => {
                ui.weak("click \"Update the bestiary\"");
            }
        }
        ui.end_row();
        ui.label("Target (HP, DEF):");
        ui.horizontal(|ui| {
            let mut hp = t.target.as_ref().map(|c| c.hp);
            let mut def = t.target.as_ref().and_then(|c| c.def);
            optional_field(ui, ui.make_persistent_id("target_hp"), &mut hp, 90.0);
            optional_field(ui, ui.make_persistent_id("target_def"), &mut def, 60.0);
            let target = (hp.is_some() || def.is_some()).then(|| DamageTarget {
                hp: hp.unwrap_or(0.0),
                def,
            });
            if target != t.target {
                t.target = target;
            }
            ui.weak("empty: the dungeon boss");
        });
        ui.end_row();
        ui.label("Buffs:");
        ui.horizontal(|ui| {
            ui.checkbox(&mut t.atk_buff, "ATK buff")
                .on_hover_text("+50 % of the total combat ATK for every member: counted in DMG");
            ui.checkbox(&mut t.after_boss, "Play after the boss")
                .on_hover_text("Every member's combat speed stays below the dungeon boss's");
        });
        ui.end_row();
    });
    if let Some(s) = t
        .dungeon
        .as_deref()
        .and_then(|n| dungeons?.floor(n))
        .and_then(|f| f.summary())
    {
        let trash = s.fastest_trash.map_or("—".into(), |v| v.to_string());
        let mini = s
            .mini_boss
            .as_ref()
            .map_or("—".into(), |e| format!("{} {}", e.name, e.spd));
        let b = &s.boss;
        ui.label(format!(
            "Trash {trash} · mini-boss {mini} · boss {} {}: {} HP, {} DEF, RES {} % (ACC capped at {} %)",
            b.name,
            b.spd,
            b.hp,
            b.def,
            b.res,
            b.res.saturating_sub(15)
        ));
    }

    ui.separator();
    ui.strong("Members");
    ui.horizontal_wrapped(|ui| {
        let mut toggled = None;
        for name in declared {
            let mut on = t
                .members
                .iter()
                .any(|m| m.trim().eq_ignore_ascii_case(name));
            let other = elsewhere(name);
            // Décocher reste possible, même si le monstre est aussi ailleurs.
            let mut response =
                ui.add_enabled(on || other.is_none(), egui::Checkbox::new(&mut on, name));
            if let Some(team) = other {
                response = response.on_disabled_hover_text(format!("Already in team {team}"));
            }
            if response.changed() {
                toggled = Some((name, on));
            }
        }
        match toggled {
            Some((name, true)) => t.members.push(name.clone()),
            Some((name, false)) => t.remove_member(name),
            None => {}
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Left to right:");
        let mut moved = None;
        let mut dropped = None;
        for (i, m) in t.members.iter().enumerate() {
            if i > 0 && ui.small_button("◀").on_hover_text("Move left").clicked() {
                moved = Some(i);
            }
            if declared.iter().any(|d| d.eq_ignore_ascii_case(m.trim())) {
                ui.label(m);
            } else {
                ui.colored_label(RED, m)
                    .on_hover_text("is not declared in [[monster]]");
                if ui.small_button("×").on_hover_text("Remove").clicked() {
                    dropped = Some(m.clone());
                }
            }
        }
        if let Some(i) = moved {
            t.members.swap(i, i - 1);
        }
        if let Some(m) = dropped {
            t.remove_member(&m);
        }
    });

    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.strong("Enemies");
        ui.label("(combat speeds):");
        let mut removed = None;
        for (k, v) in t.enemies.iter_mut().enumerate() {
            ui.add(egui::DragValue::new(v));
            if ui.small_button("−").on_hover_text("Remove").clicked() {
                removed = Some(k);
            }
        }
        if let Some(k) = removed {
            t.enemies.remove(k);
        }
        if ui.small_button("+").on_hover_text("Add").clicked() {
            t.enemies
                .push(t.enemies.last().copied().unwrap_or(DEFAULT_SPEED));
        }
    });

    ui.separator();
    ui.strong("Boosts");
    let mut removed = None;
    for (k, text) in t.boosts.iter_mut().enumerate() {
        ui.push_id(("boost", k), |ui| {
            ui.horizontal(|ui| {
                match text.split_once(" -> ") {
                    Some((a, b)) => {
                        let before = (a.trim().to_string(), b.trim().to_string());
                        let (mut a, mut b) = before.clone();
                        choice(ui, "booster", &mut a, t.members.iter().map(String::as_str));
                        ui.label("→");
                        let targets =
                            std::iter::once("all").chain(t.members.iter().map(String::as_str));
                        choice(ui, "target", &mut b, targets);
                        if (&a, &b) != (&before.0, &before.1) {
                            *text = format!("{a} -> {b}");
                        }
                    }
                    None => unreadable(ui, text, "\"A -> B\" or \"A -> all\""),
                }
                if ui.small_button("−").on_hover_text("Remove").clicked() {
                    removed = Some(k);
                }
            });
        });
    }
    if let Some(k) = removed {
        t.boosts.remove(k);
    }
    if let Some(first) = t.members.first()
        && ui.small_button("+").on_hover_text("Add a boost").clicked()
    {
        t.boosts.push(format!("{first} -> all"));
    }

    ui.separator();
    ui.strong("Speed tunes");
    ui.label("On combat speed. Empty gap: 0 if A is placed before B, 1 otherwise.");
    let mut removed = None;
    for (k, text) in t.speed_tune.iter_mut().enumerate() {
        ui.push_id(("tune", k), |ui| {
            ui.horizontal(|ui| {
                let parsed = config::parse_speed_tune(text)
                    .map(|(a, b, gap)| (a.to_string(), b.to_string(), gap));
                match parsed {
                    Some(before) => {
                        let (mut a, mut b, mut gap) = before.clone();
                        choice(ui, "a", &mut a, t.members.iter().map(String::as_str));
                        ui.label("≥");
                        let fixed = b.parse::<u32>().ok();
                        let mut right = if fixed.is_some() {
                            FIXED.to_string()
                        } else {
                            b.clone()
                        };
                        let options = t.members.iter().map(String::as_str).chain([FIXED]);
                        choice(ui, "b", &mut right, options);
                        if right == FIXED {
                            let mut speed = fixed.unwrap_or(DEFAULT_SPEED);
                            ui.add(egui::DragValue::new(&mut speed));
                            // « +170 » ou « 0170 » restent tels quels tant qu'on n'y touche pas.
                            if fixed != Some(speed) {
                                b = speed.to_string();
                            }
                        } else {
                            b = right;
                        }
                        ui.label("+");
                        optional_field(ui, ui.make_persistent_id("gap"), &mut gap, 40.0);
                        if (&a, &b, gap) != (&before.0, &before.1, before.2) {
                            *text = match gap {
                                Some(n) => format!("{a} >= {b} + {n}"),
                                None => format!("{a} >= {b}"),
                            };
                        }
                    }
                    None => unreadable(ui, text, "\"A >= B\", \"A >= B + 3\" or \"A >= 170\""),
                }
                if ui.small_button("−").on_hover_text("Remove").clicked() {
                    removed = Some(k);
                }
            });
        });
    }
    if let Some(k) = removed {
        t.speed_tune.remove(k);
    }
    if let Some(first) = t.members.first()
        && ui
            .small_button("+")
            .on_hover_text("Add a speed tune")
            .clicked()
    {
        let right = t
            .members
            .get(1)
            .cloned()
            .unwrap_or_else(|| DEFAULT_SPEED.to_string());
        t.speed_tune.push(format!("{first} >= {right}"));
    }
}

/// Une liste déroulante de noms ; une valeur hors liste s'affiche telle quelle.
fn choice<'a>(
    ui: &mut egui::Ui,
    salt: &str,
    value: &mut String,
    options: impl IntoIterator<Item = &'a str>,
) {
    egui::ComboBox::from_id_salt(salt)
        .selected_text(value.as_str())
        .show_ui(ui, |ui| {
            for o in options {
                ui.selectable_value(value, o.to_string(), o);
            }
        });
}

/// Une ligne illisible reste éditable, en rouge, sans être perdue.
fn unreadable(ui: &mut egui::Ui, text: &mut String, expected: &str) {
    ui.add(egui::TextEdit::singleline(text).text_color(RED))
        .on_hover_text(format!("Unreadable, expected: {expected}"));
}

fn content_text(c: Content) -> &'static str {
    match c {
        Content::Dungeon => "dungeon",
        Content::Arena => "arena",
        Content::Guild => "guild",
        Content::General => "general",
        Content::Raid => "raid",
    }
}
