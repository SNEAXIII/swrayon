//! La vue en cartes : chaque rune comme dans l'inventaire du jeu, avec son verdict, la gemme et
//! les meules proposées.

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense};
use swrayon::coherence;
use swrayon::export::{Rune, Sub};
use swrayon::stats;

use super::{GOLD, Row, color, pct, rarity};
use crate::result::{GREEN, ORANGE};

const RUNES: &str = "https://swarfarm.com/static/herders/images/runes";
const STARS: &str = "https://swarfarm.com/static/herders/images/stars";

const CARD_WIDTH: f32 = 190.0;
const CARD_HEIGHT: f32 = 260.0;
const GAP: f32 = 8.0;
/// Côté de l'icône de rune ; les calques SWARFARM sont dessinés pour 50 px.
const ICON: f32 = 60.0;

/// Les cartes en grille ; seules les lignes visibles sont dessinées.
pub fn show(ui: &mut egui::Ui, rows: &[Row]) {
    let per_row =
        (((ui.available_width() + GAP) / (CARD_WIDTH + 16.0 + GAP)).floor() as usize).max(1);
    let lines = rows.len().div_ceil(per_row);
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        CARD_HEIGHT + 16.0 + GAP,
        lines,
        |ui, range| {
            for line in range {
                ui.horizontal(|ui| {
                    for row in rows.iter().skip(line * per_row).take(per_row) {
                        card(ui, row);
                        ui.add_space(GAP - ui.spacing().item_spacing.x);
                    }
                });
                ui.add_space(GAP - ui.spacing().item_spacing.y);
            }
        },
    );
}

/// Une petite icône SWARFARM à la suite du texte.
pub fn small(ui: &mut egui::Ui, url: String) {
    ui.add(egui::Image::new(url).fit_to_exact_size(egui::vec2(14.0, 14.0)));
}

/// L'icône de rune comme en jeu : fond de rareté, forme du slot, symbole du set, étoiles et
/// niveau.
pub fn rune_icon(ui: &mut egui::Ui, rune: &Rune, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    let k = size / 50.0;
    let at = |x: f32, y: f32, w: f32, h: f32| {
        egui::Rect::from_min_size(
            rect.min + egui::vec2(x * k, y * k),
            egui::vec2(w * k, h * k),
        )
    };
    let paint = |url: String, r: egui::Rect| egui::Image::new(url).paint_at(ui, r);
    let bg = rarity(rune).0.to_lowercase();
    paint(format!("{RUNES}/bg_{bg}.png"), rect);
    // La forme du slot à sa taille d'origine (42×50 ou 50×38), centrée, comme SWARFARM.
    let slot = rune.slot.clamp(1, 6);
    let (w, h) = if matches!(slot, 1 | 4) {
        (42.0, 50.0)
    } else {
        (50.0, 38.0)
    };
    paint(
        format!("{RUNES}/rune{slot}.png"),
        at((50.0 - w) / 2.0, (50.0 - h) / 2.0, w, h),
    );
    // Position du symbole par slot, celle de SWARFARM.
    let (dx, dy) = [
        (9.0, 12.0),
        (7.0, 9.0),
        (7.0, 9.0),
        (9.0, 6.0),
        (11.0, 9.0),
        (10.0, 9.0),
    ][usize::from(rune.slot.clamp(1, 6)) - 1];
    if let Some(set) = stats::set_name(rune.set_id) {
        paint(
            format!("{RUNES}/{}.png", set.to_lowercase()),
            at(dx, dy, 30.0, 30.0),
        );
    }
    let star = if rune.upgrade >= 15 {
        "star-awakened"
    } else {
        "star-unawakened"
    };
    for i in 0..rune.stars.min(6) {
        paint(
            format!("{STARS}/{star}.png"),
            at(1.0 + 7.0 * f32::from(i), 0.0, 12.0, 12.0),
        );
    }
    if rune.ancient {
        paint(format!("{RUNES}/ancient.png"), at(34.0, 34.0, 16.0, 16.0));
    }
    ui.painter().text(
        rect.right_bottom() - egui::vec2(2.0, 1.0),
        Align2::RIGHT_BOTTOM,
        format!("+{}", rune.upgrade),
        FontId::proportional(13.0 * k),
        Color32::WHITE,
    );
}

/// Une sub comme en jeu : valeur sans meule, meule en doré, gemme marquée.
pub fn sub_line(ui: &mut egui::Ui, s: &Sub, ancient: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(s.stat.value_text(s.value - s.grind));
        if s.grind > 0.0 {
            ui.colored_label(GOLD, format!("+{}", s.grind));
        }
        if s.gem {
            small(ui, gem_icon(ancient));
        }
    });
}

fn gem_icon(ancient: bool) -> String {
    if ancient {
        format!("{RUNES}/icon_ancient_conversion_legend.png")
    } else {
        format!("{RUNES}/enchant_gem_legend.png")
    }
}

pub fn grind_icon(ancient: bool) -> String {
    if ancient {
        format!("{RUNES}/icon_ancient_amp_legend.png")
    } else {
        format!("{RUNES}/grindstone_legend.png")
    }
}

fn card(ui: &mut egui::Ui, row: &Row) {
    let (v, rune) = (row.v, row.r);
    let (rarity_name, rarity_color) = rarity(rune);
    egui::Frame::group(ui.style())
        .fill(Color32::from_rgb(28, 24, 22))
        .stroke((1.5, color(v.verdict)))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(CARD_WIDTH);
            ui.set_height(CARD_HEIGHT);
            // Lignes serrées : les rangées horizontales collent à leur texte au lieu de
            // prendre la hauteur d'un bouton.
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.spacing_mut().interact_size.y = 0.0;
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    rune_icon(ui, rune, ICON);
                    ui.vertical(|ui| {
                        let set = stats::set_name(rune.set_id).unwrap_or("?");
                        ui.label(RichText::new(format!("{set} ({})", rune.slot)).strong());
                        let ancient = if rune.ancient { "Ancient " } else { "" };
                        ui.label(
                            RichText::new(format!("{ancient}{rarity_name}")).color(rarity_color),
                        );
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(" {} ", v.verdict.name()))
                                    .strong()
                                    .color(Color32::BLACK)
                                    .background_color(color(v.verdict)),
                            );
                            if v.fast {
                                ui.colored_label(GOLD, "⚡ top SPD");
                            }
                        });
                    });
                });
                let main = stats::projected_main(rune);
                ui.label(
                    RichText::new(main.stat.value_text(main.value))
                        .size(17.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                if let Some(i) = rune.innate {
                    ui.label(RichText::new(i.stat.value_text(i.value)).color(rarity_color));
                }
                for s in &rune.subs {
                    sub_line(ui, s, rune.ancient);
                }
                ui.separator();
                ui.small(v.archetype.map_or("—", |a| a.name()));
                ui.small(format!(
                    "coh {} · value {} · pot {} · rank {}",
                    pct(v.coherence),
                    pct(v.value),
                    pct(v.potential),
                    pct(v.rank),
                ));
                if let Some(g) = &v.gem {
                    ui.horizontal_wrapped(|ui| {
                        small(ui, gem_icon(g.ancient));
                        ui.label(g.text());
                    });
                }
                if let Some(g) = v.grinds.first() {
                    ui.horizontal_wrapped(|ui| {
                        small(ui, grind_icon(g.ancient));
                        ui.colored_label(GOLD, coherence::grinds_text(&v.grinds));
                    });
                }
                let (place, place_color) = match (rune.owner, rune.locked) {
                    (Some(_), _) => (format!("On {}", row.place), ORANGE),
                    (None, true) => ("Inventory · locked".to_string(), GREEN),
                    (None, false) => ("Inventory".to_string(), GREEN),
                };
                ui.colored_label(place_color, place);
            });
        });
}
