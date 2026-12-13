//! L'onglet Monstres : la liste dans l'ordre de priorité, et l'éditeur du monstre choisi.

mod current;
mod identity;
mod runes;
mod stats;

use eframe::egui;
use swrayon::bestiary::Bestiary;
use swrayon::config::MonsterEntry;
use swrayon::export::{Account, Monster};
use swrayon::skills::Skills;

use crate::{App, picker};

pub fn ui(ui: &mut egui::Ui, app: &mut App) {
    egui::Panel::left("monster_list")
        .resizable(true)
        .show(ui, |ui| list(ui, app));
    let len = app.criteria.monsters.len();
    match app.selected.filter(|&i| i < len) {
        Some(i) => {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let speed_bonus = app.criteria.speed_bonus;
                let entry = &mut app.criteria.monsters[i];
                let monster = match (&app.account, &app.bestiary) {
                    (Some(a), Some(b)) => export_monster(entry, a, b),
                    _ => None,
                };
                let skills = app.skills.as_ref();
                let account = app.account.as_ref().map(|a| (a, speed_bonus));
                ui.push_id(i, |ui| editor(ui, i, entry, monster, skills, account));
            });
        }
        None => {
            ui.label("Select a monster in the list.");
        }
    }
}

fn editor(
    ui: &mut egui::Ui,
    index: usize,
    m: &mut MonsterEntry,
    monster: Option<&Monster>,
    skills: Option<&Skills>,
    account: Option<(&Account, f64)>,
) {
    identity::grid(ui, index, m, monster, skills);
    ui.separator();
    // Ses runes et ses stats actuelles, avec le bonus de vitesse du compte.
    if let (Some((a, speed_bonus)), Some(monster)) = (account, monster) {
        current::show(ui, a, monster, speed_bonus);
        ui.separator();
    }
    runes::sets(ui, m);
    ui.separator();
    runes::main_stats(ui, m);
    ui.separator();
    stats::sheet(ui, m);
    ui.separator();
    stats::fixed_speeds(ui, m);
}

enum Action {
    Swap(usize, usize),
    Remove(usize),
}

fn list(ui: &mut egui::Ui, app: &mut App) {
    ui.heading("Monsters");
    ui.label("In priority order.");
    if let Some((name, unit_id)) = picker::picker_menu(
        ui,
        "Add",
        app.account.as_ref(),
        app.bestiary.as_ref(),
        &mut app.monster_filter,
    ) {
        app.criteria.monsters.push(MonsterEntry {
            name,
            unit_id,
            focus: app.new_focus,
            ..MonsterEntry::default()
        });
        app.selected = Some(app.criteria.monsters.len() - 1);
    }
    ui.horizontal(|ui| {
        ui.label("Focus of the next one:");
        identity::focus_combo(ui, "new_focus", &mut app.new_focus);
    });
    ui.separator();
    let icons: Vec<_> = app
        .criteria
        .monsters
        .iter()
        .map(|m| app.entry_icon(&m.name, m.unit_id, 24.0))
        .collect();
    let monsters = &app.criteria.monsters;
    let mut action = None;
    let mut selected = app.selected;
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, m) in monsters.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(i > 0, egui::Button::new("▲").small())
                    .on_hover_text("Higher priority")
                    .clicked()
                {
                    action = Some(Action::Swap(i, i - 1));
                }
                if ui
                    .add_enabled(i + 1 < monsters.len(), egui::Button::new("▼").small())
                    .on_hover_text("Lower priority")
                    .clicked()
                {
                    action = Some(Action::Swap(i, i + 1));
                }
                if ui.small_button("×").on_hover_text("Remove").clicked() {
                    action = Some(Action::Remove(i));
                }
                if let Some(img) = icons[i].clone() {
                    ui.add(img);
                }
                let text = match m.unit_id {
                    Some(id) => format!("{}. {} ({id})", i + 1, m.name),
                    None => format!("{}. {}", i + 1, m.name),
                };
                if ui.selectable_label(selected == Some(i), text).clicked() {
                    selected = Some(i);
                }
                if m.missing_focus() {
                    ui.colored_label(egui::Color32::LIGHT_RED, "no focus")
                        .on_hover_text("Required to optimize: pick DMG, EHP, SPD or mixed");
                }
            });
        }
    });
    app.selected = selected;
    let monsters = &mut app.criteria.monsters;
    // La sélection suit le monstre déplacé.
    let follow = |s: usize, a: usize, b: usize| {
        if s == a {
            b
        } else if s == b {
            a
        } else {
            s
        }
    };
    match action {
        Some(Action::Swap(i, j)) => {
            monsters.swap(i, j);
            app.selected = app.selected.map(|s| follow(s, i, j));
        }
        Some(Action::Remove(i)) => {
            app.criteria.remove_monster(i);
            app.selected = match app.selected {
                Some(s) if s == i => None,
                Some(s) if s > i => Some(s - 1),
                s => s,
            };
        }
        None => {}
    }
}

/// Le monstre de l'export qu'une entrée désigne : son `unit_id`, sinon le premier qui porte
/// son nom.
fn export_monster<'a>(
    entry: &MonsterEntry,
    account: &'a Account,
    bestiary: &Bestiary,
) -> Option<&'a Monster> {
    match entry.unit_id {
        Some(id) => account.monsters.iter().find(|m| m.unit_id == id),
        None => {
            let ids = bestiary.find(entry.name.trim());
            account.monsters.iter().find(|m| ids.contains(&m.master_id))
        }
    }
}
