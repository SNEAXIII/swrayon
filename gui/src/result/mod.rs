//! L'onglet Résultat : par monstre ses stats et ses 6 runes en cartes, puis les runes à
//! déplacer et les équipes.

pub(crate) mod cards;
mod moves;
mod table;

use std::collections::HashMap;

use eframe::egui::{self, Color32, RichText};
use swrayon::export::Rune;
use swrayon::report::{self, MonsterReport, Origin, Report};
use swrayon::turns::TurnOrder;

use crate::App;

pub(crate) const RED: Color32 = Color32::from_rgb(235, 95, 95);
pub(crate) const GREEN: Color32 = Color32::from_rgb(110, 200, 110);
pub(crate) const ORANGE: Color32 = Color32::from_rgb(235, 165, 60);
pub(crate) const GREY: Color32 = Color32::GRAY;

/// Les runes de l'export par id.
type Runes<'a> = HashMap<u64, &'a Rune>;

/// Gris en place ou en preset, vert dans l'inventaire, orange sur un autre monstre.
fn origin_color(o: &Origin) -> Color32 {
    match o {
        Origin::Equipped | Origin::Preset => GREY,
        Origin::Free => GREEN,
        Origin::TakenFrom { .. } => ORANGE,
    }
}

fn origin_label(o: &Origin) -> String {
    match o {
        Origin::Equipped => "Already equipped".to_string(),
        Origin::Free => "Inventory".to_string(),
        Origin::Preset => "Preset".to_string(),
        Origin::TakenFrom { name, .. } => format!("On {name}"),
    }
}

pub fn ui(ui: &mut egui::Ui, app: &App) {
    let Some(r) = &app.report else {
        ui.label("Run a computation");
        return;
    };
    let runes: Runes = app
        .account
        .iter()
        .flat_map(|a| &a.runes)
        .map(|r| (r.id, r))
        .collect();

    egui::ScrollArea::both().show(ui, |ui| {
        if let Some(stopped) = &r.stopped {
            ui.colored_label(ORANGE, format!("Warning: {stopped}"));
            ui.add_space(6.0);
        }
        for m in &r.monsters {
            monster(ui, app, m, &runes);
            ui.add_space(6.0);
        }
        ui.separator();
        moves::runes_to_move(ui, app, r, &runes);
        summary(ui, app, r);
    });
}

/// Une section repliable : icône, tableau des stats, hexagone des runes.
fn monster(ui: &mut egui::Ui, app: &App, m: &MonsterReport, runes: &Runes) {
    let title = RichText::new(m.title()).strong();
    let title = if m.problem.is_some() {
        title.color(RED)
    } else {
        title
    };
    egui::CollapsingHeader::new(title)
        .id_salt((m.unit_id, &m.team))
        .default_open(true)
        .show(ui, |ui| {
            if let Some(p) = &m.problem {
                ui.colored_label(RED, format!("{p} (keeps its current runes)"));
            } else if m.stopped {
                ui.colored_label(ORANGE, "Search stopped: not proven optimal");
            }
            ui.horizontal_top(|ui| {
                if let Some(img) = app.unit_icon(m.unit_id, 64.0) {
                    ui.add(img);
                }
                ui.vertical(|ui| {
                    table::stats_table(ui, m);
                    if let (Some(text), Some(a)) = (m.accuracy_text(), &m.accuracy) {
                        let capped = a.acc >= a.capped_at - 1e-9;
                        ui.colored_label(if capped { GREEN } else { RED }, text);
                    }
                });
                ui.add_space(12.0);
                cards::hexagon(ui, m, runes);
            });
            cards::gear(ui, m);
        });
}

/// Les équipes, les donneurs et les totaux.
fn summary(ui: &mut egui::Ui, app: &App, r: &Report) {
    for t in &r.teams {
        ui.separator();
        ui.strong(format!("Team {}", t.name));
        match &t.before {
            Some(b) => {
                order(ui, b, " before");
                order(ui, &t.order, " after");
            }
            None => order(ui, &t.order, ""),
        }
        if let Some(kill) = &t.kill {
            ui.colored_label(RED, format!("Floor not cleared: {kill}"));
        }
    }
    ui.separator();
    ui.label(format!("Donors: {}", r.donors_text()));
    if let Some(gain) = r.score_gain_text() {
        ui.label(format!("Total score gain: {gain}"));
    }
    ui.label(format!(
        "Total removal cost: {}",
        report::mana(r.removal_cost)
    ));
    ui.label(format!(
        "Written to {} in {:.1} s",
        app.result_path.display(),
        app.elapsed.as_secs_f64()
    ));
}

fn order(ui: &mut egui::Ui, order: &TurnOrder, when: &str) {
    ui.label(format!(
        "Turn order{when} (tick): {}",
        report::turns_text(order)
    ));
    match &order.cut {
        Some(cut) => _ = ui.colored_label(RED, format!("Cut{when}: {cut}")),
        None => _ = ui.label(format!("No cut{when}")),
    }
}
