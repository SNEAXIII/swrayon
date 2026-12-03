//! Les contraintes chiffrées d'un monstre : min/max/poids des stats et vitesses fixes.

use std::collections::BTreeMap;

use eframe::egui;
use swrayon::config::MonsterEntry;
use swrayon::derived::Derived;
use swrayon::stats::Sheet;

use crate::widgets::optional_field;

pub fn sheet(ui: &mut egui::Ui, m: &mut MonsterEntry) {
    ui.strong("Sheet stats");
    ui.label("Empty cell: no constraint.");
    egui::Grid::new("sheet").num_columns(5).show(ui, |ui| {
        ui.label("");
        ui.label("min");
        ui.label("max");
        ui.label("weight");
        ui.label("from runes").on_hover_text(
            "Min and max count what runes and sets add, without the base stat (and, for SPD,              without the account bonus and lead): SPD 160 means +160",
        );
        ui.end_row();
        let base = ui.scope_id();
        for f in Sheet::ALL {
            ui.label(f.name());
            for (col, map) in [
                ("min", &mut m.min),
                ("max", &mut m.max),
                ("weight", &mut m.weights),
            ] {
                map_cell(ui, base.with((col, f.name())), map, f.name());
            }
            let mut on = m.from_runes.iter().any(|n| n == f.name());
            if ui.checkbox(&mut on, "").changed() {
                m.from_runes.retain(|n| n != f.name());
                if on {
                    m.from_runes.push(f.name().to_string());
                }
            }
            ui.end_row();
        }
        // Stats de combat (tours, guilde, lead) : minimum et poids, pas de maximum.
        for d in Derived::ALL {
            ui.label(d.name());
            map_cell(ui, base.with(("min", d.name())), &mut m.min, d.name());
            ui.weak("—");
            map_cell(
                ui,
                base.with(("weight", d.name())),
                &mut m.weights,
                d.name(),
            );
            ui.end_row();
        }
    });
}

pub fn fixed_speeds(ui: &mut egui::Ui, m: &mut MonsterEntry) {
    ui.strong("Fixed speeds");
    ui.label("One per line: \"Name >= 170\".");
    let mut removed = None;
    for (k, text) in m.speed_tune.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.text_edit_singleline(text);
            if ui.small_button("−").clicked() {
                removed = Some(k);
            }
        });
    }
    if let Some(k) = removed {
        m.speed_tune.remove(k);
    }
    if ui.small_button("+").clicked() {
        m.speed_tune.push(format!("{} >= ", m.name.trim()));
    }
}

/// Une case facultative d'une table `min`/`max`/`weights` du TOML.
fn map_cell(ui: &mut egui::Ui, id: egui::Id, map: &mut BTreeMap<String, f64>, key: &str) {
    let mut value = map.get(key).copied();
    optional_field(ui, id, &mut value, 60.0);
    match value {
        Some(v) => map.insert(key.to_string(), v),
        None => map.remove(key),
    };
}
