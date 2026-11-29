//! Les membres d'une équipe, leur ordre, et les vitesses des ennemis.

use eframe::egui;
use swrayon::config::TeamEntry;

use super::RED;
use super::rules::DEFAULT_SPEED;

pub fn members<'a>(
    ui: &mut egui::Ui,
    t: &mut TeamEntry,
    declared: &[String],
    elsewhere: &dyn Fn(&str) -> Option<&'a str>,
) {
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
}

pub fn enemies(ui: &mut egui::Ui, t: &mut TeamEntry) {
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
}
