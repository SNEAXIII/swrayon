//! Le build actuel d'un monstre, d'après l'export : ses stats et ses 6 runes en hexagone.

use eframe::egui;
use swrayon::export::{Account, Monster, Rune};
use swrayon::gear::{self, GearEffects};
use swrayon::report;
use swrayon::stats::{self, Sheet};

use crate::result::GREY;
use crate::result::cards::{artifact_rarity, empty, hexagon_with, rune_card};

pub fn show(ui: &mut egui::Ui, account: &Account, m: &Monster, speed_bonus: f64) {
    let mut worn: Vec<&Rune> = account
        .runes
        .iter()
        .filter(|r| r.owner == Some(m.unit_id))
        .collect();
    worn.sort_by_key(|r| r.slot);
    let joker = stats::intangible_set(&worn);
    let loadout = gear::equipped(account, m.unit_id);
    // Comme la fiche du jeu : base, runes projetées à +15, sets, mains d'artefacts et relique.
    let sheet = GearEffects::of(m, &loadout).apply(stats::sheet_stats(m, &worn, joker));
    // ponytail: sans le lead ni les tours, inconnus hors d'une équipe résolue ; la vitesse de
    // combat n'a que le bonus du compte.
    let speed = stats::combat_speed(m, &sheet, speed_bonus);

    let active = stats::active_sets(&worn, joker);
    let mut sets: Vec<String> = active
        .iter()
        .map(|&s| stats::set_name(s).unwrap_or("?").to_string())
        .collect();
    if let Some(i) = joker.and_then(|j| active.iter().position(|&s| s == j)) {
        sets[i].push_str(" (Intangible)");
    }
    let sets = if sets.is_empty() {
        "none".to_string()
    } else {
        sets.join(", ")
    };

    egui::CollapsingHeader::new(egui::RichText::new("Current build").strong())
        .id_salt(("current", m.unit_id))
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    table(ui, m, &sheet, speed);
                    ui.weak("Runes at +15, sets, artifacts and relic;");
                    ui.weak("combat speed with the account bonus, no lead.");
                    for a in loadout.artifacts.iter().flatten() {
                        let main = a
                            .main
                            .map_or(String::new(), |(s, v)| format!(" {} {v}", s.name()));
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "Artifact {} ({})",
                                a.slot,
                                report::artifact_kind(a)
                            ));
                            artifact_rarity(ui, a.natural_rank);
                            ui.label(main.trim_start());
                        });
                    }
                    if let Some(r) = loadout.relic {
                        let main = r
                            .main
                            .map_or(String::new(), |(s, v)| format!(": {} {v}", s.name()));
                        ui.label(format!("Relic {:?} +{}{main}", r.family, r.upgrade));
                    }
                });
                ui.add_space(12.0);
                hexagon_with(ui, &sets, |ui, slot| {
                    match worn.iter().find(|r| r.slot == slot) {
                        Some(r) => rune_card(ui, r, GREY, false, |_| {}),
                        None => empty(ui, slot),
                    }
                });
            });
        });
}

/// stat | base | bonus | total, puis vitesse de combat et ticks.
fn table(ui: &mut egui::Ui, m: &Monster, sheet: &stats::Stats, speed: f64) {
    egui::Grid::new(("current_stats", m.unit_id))
        .striped(true)
        .show(ui, |ui| {
            for h in ["Stat", "Base", "Bonus", "Total"] {
                ui.strong(h);
            }
            ui.end_row();
            for f in Sheet::ALL {
                let (base, total) = (m.base[f].round(), sheet[f].round());
                ui.label(f.name());
                ui.label(base.to_string());
                if total > base {
                    ui.label(format!("+{}", total - base));
                } else {
                    ui.weak("=");
                }
                ui.strong(total.to_string());
                ui.end_row();
            }
            ui.label("Combat speed");
            ui.label("");
            ui.label("");
            ui.strong(format!("{:.0}", speed.floor()));
            ui.end_row();
            ui.label("Ticks");
            ui.label("");
            ui.label("");
            ui.strong(stats::ticks(speed).to_string());
            ui.end_row();
        });
}
