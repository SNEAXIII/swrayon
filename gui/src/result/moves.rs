//! Les runes à déplacer, par monstre qui les reçoit : on ouvre le monstre et on équipe. Une rune
//! prise à un autre monstre affiche son coût de retrait, et chaque monstre son coût total.

use eframe::egui::{self, RichText};
use swrayon::report::{self, Origin, Report, RuneReport};

use super::cards::main_text;
use super::{Runes, origin_color, origin_label};
use crate::App;
use crate::icons::set_icon;

pub fn runes_to_move(ui: &mut egui::Ui, app: &App, r: &Report, runes: &Runes) {
    ui.heading("Runes to move");
    let mut any = false;
    for m in &r.monsters {
        let moves: Vec<&RuneReport> = m
            .runes
            .iter()
            .filter(|rr| rr.origin != Origin::Equipped)
            .collect();
        if moves.is_empty() {
            continue;
        }
        any = true;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(img) = app.unit_icon(m.unit_id, 32.0) {
                ui.add(img);
            }
            let n = moves.len();
            let team = m.team.as_ref().map_or(String::new(), |t| format!(" [{t}]"));
            ui.strong(format!(
                "{}{team} · {n} rune{}",
                m.name,
                if n > 1 { "s" } else { "" }
            ));
            ui.weak(format!("removal cost {}", report::mana(m.removal_cost)));
        });
        egui::Grid::new(("moves", m.unit_id, &m.team))
            .striped(true)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                for rr in moves {
                    ui.label(format!("Slot {}", rr.slot));
                    ui.horizontal(|ui| {
                        ui.add(set_icon(&rr.set, 18.0));
                        ui.label(&rr.set);
                    });
                    ui.label(format!("{}★ +{}", rr.stars, rr.upgrade));
                    let rune = runes.get(&rr.id);
                    let main = rune.map_or_else(|| rr.main.clone(), |r| main_text(r));
                    ui.strong(main);
                    ui.horizontal(|ui| {
                        if let Origin::TakenFrom { unit_id, .. } = rr.origin
                            && let Some(img) = app.unit_icon(unit_id, 18.0)
                        {
                            ui.add(img);
                        }
                        ui.label(
                            RichText::new(origin_label(&rr.origin)).color(origin_color(&rr.origin)),
                        );
                    });
                    match (&rr.origin, rune) {
                        (Origin::TakenFrom { .. }, Some(r)) => {
                            ui.weak(format!("removal {}", report::mana(report::removal_cost(r))))
                        }
                        _ => ui.label(""),
                    };
                    ui.end_row();
                }
            });
    }
    if !any {
        ui.label("None: every rune is already equipped");
    }
}
