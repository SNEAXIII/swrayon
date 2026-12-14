//! Le tableau des stats d'un monstre, avant/après le build.

use eframe::egui;
use swrayon::report::{DerivedReport, MonsterReport};

use super::{GREEN, RED};

/// stat | avant | après | écart | en combat, ou stat | valeur | en combat sans état avant.
/// « In combat » : les stats totales du build en combat (tours, guilde, lead, relique).
pub fn stats_table(ui: &mut egui::Ui, m: &MonsterReport) {
    egui::Grid::new(("stats", m.unit_id, &m.team))
        .striped(true)
        .show(ui, |ui| match &m.before {
            Some(b) => {
                for h in ["Stat", "Before", "After", "Change", "In combat"] {
                    ui.strong(h);
                }
                ui.end_row();
                for (((name, old), (_, new)), (_, total)) in
                    b.stats.iter().zip(&m.stats).zip(&m.combat)
                {
                    diff_row(ui, name, old.round(), new.round(), false);
                    ui.label(format!("{total:.0}"));
                    ui.end_row();
                }
                let speed = (b.combat_speed.floor(), m.combat_speed.floor());
                diff_row(ui, "Combat speed", speed.0, speed.1, false);
                ui.end_row();
                diff_row(ui, "Ticks", b.ticks.into(), m.ticks.into(), true);
                ui.end_row();
                for (i, d) in m.derived.iter().enumerate() {
                    let old = b.derived.get(i).copied().unwrap_or(d.value);
                    diff_row(ui, &derived_name(d), old.round(), d.value.round(), false);
                    ui.end_row();
                }
            }
            None => {
                for h in ["Stat", "Value", "In combat"] {
                    ui.strong(h);
                }
                ui.end_row();
                for ((name, v), (_, total)) in m.stats.iter().zip(&m.combat) {
                    ui.label(*name);
                    ui.label(format!("{v:.0}"));
                    ui.label(format!("{total:.0}"));
                    ui.end_row();
                }
                ui.label("Combat speed");
                ui.label(format!("{:.0}", m.combat_speed.floor()));
                ui.end_row();
                ui.label("Ticks");
                ui.label(m.ticks.to_string());
                ui.end_row();
                for d in &m.derived {
                    ui.label(derived_name(d));
                    ui.label(format!("{:.0}", d.value));
                    ui.end_row();
                }
            }
        });
}

/// « DMG (S3 Dark Force) », « EHP ».
fn derived_name(d: &DerivedReport) -> String {
    match &d.skill {
        Some(s) => format!("{} ({s})", d.name),
        None => d.name.to_string(),
    }
}

/// Les cellules avant/après d'une ligne, l'écart en vert s'il améliore, en rouge sinon ; à
/// l'appelant de finir la ligne.
fn diff_row(ui: &mut egui::Ui, name: &str, before: f64, after: f64, lower_is_better: bool) {
    ui.label(name);
    ui.label(before.to_string());
    ui.label(after.to_string());
    let d = after - before;
    if d == 0.0 {
        ui.weak("=");
    } else {
        let sign = if d < 0.0 { '−' } else { '+' };
        let color = if (d > 0.0) != lower_is_better {
            GREEN
        } else {
            RED
        };
        ui.colored_label(color, format!("{sign}{}", d.abs()));
    }
}
