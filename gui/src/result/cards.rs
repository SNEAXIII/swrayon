//! Les 6 runes d'un monstre en cartes, disposées en hexagone comme en jeu.

use eframe::egui::{self, Color32, RichText};
use swrayon::export::Rune;
use swrayon::report::{ArtifactReport, MonsterReport, Origin, RelicReport, RuneReport};
use swrayon::stats;

use super::{GREY, ORANGE, Runes, origin_color, origin_label};
use crate::runes::cards::{grind_icon, rune_icon, small, sub_line};
use crate::runes::{GOLD, rarity};

const CARD_WIDTH: f32 = 210.0;
/// Hauteur fixe d'une carte, pour aligner l'hexagone.
const CARD_HEIGHT: f32 = 156.0;
const GAP: f32 = 8.0;
/// Hauteur hors tout d'une carte : contenu, marges (8) et bordure.
const OUTER: f32 = CARD_HEIGHT + 2.0 * 8.0 + 3.0;

/// Comme en jeu, dans le sens des aiguilles d'une montre : 1 en haut, 4 en bas, les côtés
/// décalés d'une demi-carte.
pub fn hexagon(ui: &mut egui::Ui, m: &MonsterReport, runes: &Runes) {
    for (column, offset) in [([6, 5], true), ([1, 4], false), ([2, 3], true)] {
        ui.vertical(|ui| {
            if offset {
                ui.add_space((OUTER + GAP) / 2.0);
            }
            for (k, slot) in column.into_iter().enumerate() {
                if k == 1 && !offset {
                    // Le centre de l'hexagone : les sets du monstre.
                    ui.allocate_ui(egui::vec2(CARD_WIDTH, OUTER), |ui| {
                        ui.set_height(OUTER);
                        ui.vertical_centered(|ui| {
                            ui.add_space(OUTER / 2.0 - 18.0);
                            ui.weak("Sets");
                            ui.strong(m.sets_text());
                        });
                    });
                    ui.add_space(GAP);
                }
                // Une rune absente de l'export chargé (fichier changé sur le disque depuis) :
                // slot vide.
                match m
                    .runes
                    .iter()
                    .find(|r| r.slot == slot)
                    .and_then(|rr| Some((rr, *runes.get(&rr.id)?)))
                {
                    Some((rr, rune)) => card(ui, rr, rune),
                    None => empty(ui, slot),
                }
                ui.add_space(GAP);
            }
        });
    }
}

/// La main stat projetée à +15.
pub fn main_text(rune: &Rune) -> String {
    let main = stats::projected_main(rune);
    main.stat.value_text(main.value)
}

/// Une rune comme dans SWOP : en-tête, main stat, innée, subs, provenance et meule conseillée.
fn card(ui: &mut egui::Ui, rr: &RuneReport, rune: &Rune) {
    let color = origin_color(&rr.origin);
    ui.scope(|ui| {
        // Les runes en place s'effacent : l'œil va à ce qu'il faut déplacer.
        if rr.origin == Origin::Equipped {
            ui.multiply_opacity(0.45);
        }
        egui::Frame::group(ui.style())
            .stroke((1.5, color))
            .corner_radius(6)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(CARD_WIDTH);
                    ui.set_height(CARD_HEIGHT);
                    // Comme l'onglet Runes : l'icône de jeu porte slot, set, étoiles, rareté et
                    // niveau ; l'innée prend la couleur de rareté, les meules le doré, la gemme
                    // son icône.
                    ui.horizontal(|ui| {
                        rune_icon(ui, rune, 30.0);
                        ui.label(RichText::new(main_text(rune)).strong().size(16.0));
                        if rune.upgrade < 15 {
                            ui.weak("→ +15");
                        }
                    });
                    if let Some(i) = rune.innate {
                        ui.colored_label(rarity(rune).1, i.stat.value_text(i.value));
                    }
                    for s in &rune.subs {
                        sub_line(ui, s, rune.ancient);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(" {} ", origin_label(&rr.origin)))
                                .color(Color32::BLACK)
                                .background_color(color),
                        );
                        if let Some(g) = &rr.grind {
                            small(ui, grind_icon(rune.ancient));
                            ui.colored_label(GOLD, g.trim_start_matches("grind "))
                                .on_hover_text(g);
                        }
                    });
                })
            });
    });
}

/// Slot sans rune : une carte vide, pour garder l'hexagone.
fn empty(ui: &mut egui::Ui, slot: u8) {
    egui::Frame::group(ui.style())
        .stroke((1.5, GREY))
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(CARD_WIDTH);
            ui.set_height(CARD_HEIGHT);
            ui.weak(format!("Slot {slot} · no rune"));
        });
}

/// Sous l'hexagone : les skills sous leur niveau max, les deux artefacts, la relique, puis les
/// propositions repliées.
pub fn gear(ui: &mut egui::Ui, m: &MonsterReport) {
    if !m.skills_not_max.is_empty() {
        ui.colored_label(
            ORANGE,
            format!(
                "Skills below max in the export: {} (simulated at max)",
                m.skills_not_max.join(", ")
            ),
        );
    }
    for a in &m.artifacts {
        artifact_line(ui, a);
    }
    if let Some(r) = &m.relic {
        relic_line(ui, r);
    }
    if !m.proposals.is_empty() {
        egui::CollapsingHeader::new(format!("Proposals ({})", m.proposals.len()))
            .id_salt(("proposals", m.unit_id, &m.team))
            .default_open(false)
            .show(ui, |ui| {
                for (i, p) in m.proposals.iter().enumerate() {
                    let first = if i == 0 { " (assigned)" } else { "" };
                    ui.label(format!("{}. {}{first}", i + 1, p.text()));
                }
            });
    }
}

/// « Artifact 1 (Fire) HP 1500 · CD S3 +6% » puis la provenance (ou « preset »).
fn artifact_line(ui: &mut egui::Ui, a: &ArtifactReport) {
    let color = origin_color(&a.origin);
    ui.horizontal(|ui| {
        let effects = if a.effects.is_empty() {
            String::new()
        } else {
            format!(" · {}", a.effects.join(", "))
        };
        ui.label(format!(
            "Artifact {} ({}) {}{effects}",
            a.slot, a.kind, a.main
        ));
        ui.label(
            RichText::new(format!(" {} ", origin_label(&a.origin)))
                .color(Color32::BLACK)
                .background_color(color),
        );
        if a.removal_cost > 0 {
            ui.weak(format!("removal {}", swrayon::report::mana(a.removal_cost)));
        }
    });
}

/// « Relic Valiant (SPD) +15: ATK% 20 · bonus ATK +12% · engraved ».
fn relic_line(ui: &mut egui::Ui, r: &RelicReport) {
    ui.horizontal(|ui| {
        ui.label(r.text());
    });
}
