//! Les règles d'une équipe : boosts (« A -> B ») et speed tunes (« A >= B + n »).

use eframe::egui;
use swrayon::config::{self, TeamEntry};

use super::RED;
use crate::widgets::optional_field;

/// Choix de la droite d'un speed tune quand c'est une vitesse de combat fixe.
const FIXED: &str = "fixed speed";
/// Valeur proposée pour une nouvelle vitesse fixe ou un nouvel ennemi.
pub const DEFAULT_SPEED: u32 = 100;

pub fn boosts(ui: &mut egui::Ui, t: &mut TeamEntry) {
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
}

pub fn speed_tunes(ui: &mut egui::Ui, t: &mut TeamEntry) {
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
