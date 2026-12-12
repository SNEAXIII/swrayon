//! L'onglet Équipes : une section repliable par équipe.

mod identity;
mod members;
mod rules;

use eframe::egui;
use swrayon::config::TeamEntry;
use swrayon::dungeons::Dungeons;

use crate::App;

const RED: egui::Color32 = egui::Color32::RED;

pub fn ui(ui: &mut egui::Ui, app: &mut App) {
    if ui.button("Add a team").clicked() {
        let name = format!("team {}", app.criteria.teams.len() + 1);
        app.criteria.teams.push(TeamEntry {
            name,
            ..TeamEntry::default()
        });
    }
    // Les `[[monster]]` déclarés, un nom par doublon.
    let mut declared: Vec<String> = Vec::new();
    for m in &app.criteria.monsters {
        let name = m.name.trim();
        if !name.is_empty() && !declared.iter().any(|d| d.eq_ignore_ascii_case(name)) {
            declared.push(name.to_string());
        }
    }
    // (index de l'équipe, membre, nom de l'équipe, preset), pour griser les membres d'une autre
    // équipe sans preset (seules deux équipes sans preset ne partagent pas un monstre).
    let taken: Vec<(usize, String, String, bool)> = app
        .criteria
        .teams
        .iter()
        .enumerate()
        .flat_map(|(ti, t)| {
            t.members
                .iter()
                .map(move |m| (ti, m.trim().to_string(), t.name.clone(), t.preset))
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
                        let own_preset = team.preset;
                        let elsewhere = |name: &str| {
                            taken
                                .iter()
                                .find(|(t, m, _, preset)| {
                                    *t != ti
                                        && !own_preset
                                        && !preset
                                        && m.eq_ignore_ascii_case(name)
                                })
                                .map(|(_, _, team, _)| team.as_str())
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
    identity::grid(ui, t, dungeons);
    identity::dungeon_summary(ui, t, dungeons);
    ui.separator();
    members::members(ui, t, declared, elsewhere);
    ui.separator();
    members::enemies(ui, t);
    ui.separator();
    rules::boosts(ui, t);
    ui.separator();
    rules::speed_tunes(ui, t);
}
