//! Les contraintes de runes d'un monstre : combinaisons de sets et main stats imposées.

use eframe::egui;
use swrayon::config::MonsterEntry;
use swrayon::export::Stat;
use swrayon::stats;

pub fn sets(ui: &mut egui::Ui, m: &mut MonsterEntry) {
    ui.strong("Set combinations");
    let mut removed_combo = None;
    // Pièces d'un set par son nom (2 si inconnu, comme `stats::set_pieces`).
    let pieces = |name: &str| stats::set_id(name).map_or(2, stats::set_pieces);
    for (ci, combo) in m.sets.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            let mut removed_set = None;
            let total: usize = combo.iter().map(|s| pieces(s)).sum();
            // Place pour chaque set : 6 runes moins les autres sets de la combinaison.
            let rooms: Vec<usize> = combo
                .iter()
                .map(|s| 6 - (total - pieces(s)).min(6))
                .collect();
            for (si, set) in combo.iter_mut().enumerate() {
                let room = rooms[si];
                egui::ComboBox::from_id_salt(("set", ci, si))
                    .selected_text(set.as_str())
                    .show_ui(ui, |ui| {
                        for &(id, name, n) in stats::SETS {
                            // Intangible complète déjà n'importe quel set : `resolve` le refuse.
                            if id != stats::INTANGIBLE && n <= room {
                                ui.selectable_value(set, name.to_string(), name);
                            }
                        }
                    });
                if ui
                    .small_button("−")
                    .on_hover_text("Remove this set")
                    .clicked()
                {
                    removed_set = Some(si);
                }
            }
            if let Some(si) = removed_set {
                combo.remove(si);
            }
            // Energy, un set de 2 : il ne reste de la place qu'avec 2 runes libres.
            if ui
                .add_enabled(total + 2 <= 6, egui::Button::new("+").small())
                .on_hover_text("Add a set")
                .on_disabled_hover_text("No room left: 6 runes")
                .clicked()
            {
                combo.push(stats::SETS[0].1.to_string());
            }
            if ui.button("Remove the combination").clicked() {
                removed_combo = Some(ci);
            }
        });
    }
    if let Some(ci) = removed_combo {
        m.sets.remove(ci);
    }
    // Une combinaison dont on a retiré le dernier set ne contraint plus rien : elle part avec.
    m.sets.retain(|combo| !combo.is_empty());
    if ui.button("+ combination").clicked() {
        m.sets.push(vec![stats::SETS[0].1.to_string()]);
    }
}

pub fn main_stats(ui: &mut egui::Ui, m: &mut MonsterEntry) {
    ui.strong("Main stats");
    for (label, slot) in [
        ("Slot 2", &mut m.slot2),
        ("Slot 4", &mut m.slot4),
        ("Slot 6", &mut m.slot6),
    ] {
        ui.horizontal_wrapped(|ui| {
            let mut imposed = slot.is_some();
            if ui
                .checkbox(&mut imposed, format!("{label}: enforce"))
                .on_hover_text(
                    "Unchecked: the phenotype's, otherwise all. Checked with no box: \
                     all, even with a phenotype.",
                )
                .changed()
            {
                *slot = imposed.then(Vec::new);
            }
            if let Some(names) = slot {
                for s in Stat::ALL {
                    let mut on = names.iter().any(|n| n == s.name());
                    if ui.checkbox(&mut on, s.name()).changed() {
                        if on {
                            names.push(s.name().to_string());
                        } else {
                            names.retain(|n| n != s.name());
                        }
                    }
                }
            }
        });
    }
}
