use std::collections::HashMap;

use eframe::egui::{self, Color32, RichText};
use swrayon::export::Rune;
use swrayon::report::{self, MonsterReport, RuneReport};
use swrayon::stats;
use swrayon::turns::TurnOrder;

use crate::App;

const RED: Color32 = Color32::from_rgb(235, 95, 95);
const GREEN: Color32 = Color32::from_rgb(110, 200, 110);
const ORANGE: Color32 = Color32::from_rgb(235, 165, 60);
const GREY: Color32 = Color32::GRAY;
const CARD_WIDTH: f32 = 210.0;
/// Hauteur fixe d'une carte, pour aligner l'hexagone.
const CARD_HEIGHT: f32 = 156.0;
const GAP: f32 = 8.0;
/// Hauteur hors tout d'une carte : contenu, marges (8) et bordure.
const OUTER: f32 = CARD_HEIGHT + 2.0 * 8.0 + 3.0;

/// D'où vient une rune du build.
enum Source {
    InPlace,
    Inventory,
    On(String),
}

impl Source {
    fn color(&self) -> Color32 {
        match self {
            Source::InPlace => GREY,
            Source::Inventory => GREEN,
            Source::On(_) => ORANGE,
        }
    }

    fn label(&self) -> String {
        match self {
            Source::InPlace => "Déjà en place".to_string(),
            Source::Inventory => "Inventaire".to_string(),
            Source::On(name) => format!("Sur {name}"),
        }
    }
}

/// Le dernier rapport : par monstre ses stats et ses 6 runes en cartes, puis les runes à
/// déplacer et les équipes.
pub fn ui(ui: &mut egui::Ui, app: &App) {
    let Some(r) = &app.report else {
        ui.label("Lance un calcul");
        return;
    };
    let runes: HashMap<u64, &Rune> = app
        .account
        .iter()
        .flat_map(|a| &a.runes)
        .map(|r| (r.id, r))
        .collect();
    let source = |rr: &RuneReport| match rr.origin.strip_prefix("pris sur ") {
        Some(name) => Source::On(name.to_string()),
        None if rr.origin == "libre" => Source::Inventory,
        None => Source::InPlace,
    };

    egui::ScrollArea::both().show(ui, |ui| {
        for m in &r.monsters {
            let title = RichText::new(m.title()).strong();
            let title = if m.problem.is_some() {
                title.color(RED)
            } else {
                title
            };
            egui::CollapsingHeader::new(title)
                .id_salt(m.unit_id)
                .default_open(true)
                .show(ui, |ui| {
                    if let Some(p) = &m.problem {
                        ui.colored_label(RED, format!("{p} (garde ses runes actuelles)"));
                    }
                    ui.horizontal_top(|ui| {
                        if let Some(img) = app.unit_icon(m.unit_id, 64.0) {
                            ui.add(img);
                        }
                        ui.vertical(|ui| {
                            stats_table(ui, m);
                            if let (Some(text), Some(a)) = (m.accuracy_text(), &m.accuracy) {
                                let capped = a.acc >= a.capped_at - 1e-9;
                                ui.colored_label(if capped { GREEN } else { RED }, text);
                            }
                        });
                        ui.add_space(12.0);
                        // Comme en jeu, dans le sens des aiguilles d'une montre : 1 en haut,
                        // 4 en bas, les côtés décalés d'une demi-carte.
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
                                    match m.runes.iter().find(|r| r.slot == slot) {
                                        Some(rr) => match runes.get(&rr.id) {
                                            Some(rune) => card(ui, rr, rune, &source(rr)),
                                            None => fallback(ui, rr),
                                        },
                                        None => empty(ui, slot),
                                    }
                                    ui.add_space(GAP);
                                }
                            });
                        }
                    });
                });
            ui.add_space(6.0);
        }

        ui.separator();
        ui.heading("Runes à déplacer");
        // Par monstre qui les reçoit, comme en jeu : on ouvre le monstre et on équipe.
        let donor = |name: &str| r.donors.iter().find(|d| d.name == name).map(|d| d.unit_id);
        let mut any = false;
        for m in &r.monsters {
            let moves: Vec<&RuneReport> = m
                .runes
                .iter()
                .filter(|rr| !matches!(source(rr), Source::InPlace))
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
                ui.strong(format!(
                    "{} · {n} rune{}",
                    m.name,
                    if n > 1 { "s" } else { "" }
                ));
            });
            egui::Grid::new(("moves", m.unit_id))
                .striped(true)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for rr in moves {
                        ui.label(format!("Slot {}", rr.slot));
                        ui.horizontal(|ui| {
                            ui.add(crate::set_icon(&rr.set, 18.0));
                            ui.label(&rr.set);
                        });
                        ui.label(format!("{}★ +{}", rr.stars, rr.upgrade));
                        let main = runes
                            .get(&rr.id)
                            .map_or_else(|| rr.main.clone(), |r| main_text(r));
                        ui.strong(main);
                        let s = source(rr);
                        ui.horizontal(|ui| {
                            // ponytail: donneur retrouvé par son nom, le premier si homonymes.
                            if let Source::On(name) = &s
                                && let Some(img) =
                                    donor(name).and_then(|id| app.unit_icon(id, 18.0))
                            {
                                ui.add(img);
                            }
                            ui.label(RichText::new(s.label()).color(s.color()));
                        });
                        ui.end_row();
                    }
                });
        }
        if !any {
            ui.label("Aucune : toutes les runes sont déjà en place");
        }

        for t in &r.teams {
            ui.separator();
            ui.strong(format!("Équipe {}", t.name));
            match &t.before {
                Some(b) => {
                    order(ui, b, " avant");
                    order(ui, &t.order, " après");
                }
                None => order(ui, &t.order, ""),
            }
        }
        ui.separator();
        ui.label(format!("Donneurs : {}", r.donors_text()));
        if let Some(gain) = r.score_gain_text() {
            ui.label(format!("Gain de score total : {gain}"));
        }
        ui.label(format!(
            "Coût de retrait total : {}",
            report::mana(r.removal_cost)
        ));
        ui.label(format!(
            "Écrit dans {} en {:.1} s",
            app.result_path.display(),
            app.elapsed.as_secs_f64()
        ));
    });
}

/// stat | avant | après | écart, ou stat | valeur sans état avant.
fn stats_table(ui: &mut egui::Ui, m: &MonsterReport) {
    egui::Grid::new(("stats", m.unit_id))
        .striped(true)
        .show(ui, |ui| match &m.before {
            Some(b) => {
                for h in ["Stat", "Avant", "Après", "Écart"] {
                    ui.strong(h);
                }
                ui.end_row();
                for ((name, old), (_, new)) in b.stats.iter().zip(&m.stats) {
                    diff_row(ui, name, old.round(), new.round(), false);
                }
                let speed = (b.combat_speed.floor(), m.combat_speed.floor());
                diff_row(ui, "Vitesse de combat", speed.0, speed.1, false);
                diff_row(ui, "Ticks", b.ticks.into(), m.ticks.into(), true);
                for (i, d) in m.derived.iter().enumerate() {
                    let old = b.derived.get(i).copied().unwrap_or(d.value);
                    diff_row(ui, &derived_name(d), old.round(), d.value.round(), false);
                }
            }
            None => {
                for (name, v) in &m.stats {
                    ui.label(*name);
                    ui.label(format!("{v:.0}"));
                    ui.end_row();
                }
                ui.label("Vitesse de combat");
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
fn derived_name(d: &report::DerivedReport) -> String {
    match &d.skill {
        Some(s) => format!("{} ({s})", d.name),
        None => d.name.to_string(),
    }
}

/// Une ligne avant/après, l'écart en vert s'il améliore, en rouge sinon.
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
    ui.end_row();
}

/// La main stat projetée à +15.
fn main_text(rune: &Rune) -> String {
    let main = stats::projected_main(rune);
    main.stat.value_text(main.value)
}

/// Une rune comme dans SWOP : en-tête, main stat, innée, subs, provenance et meule conseillée.
fn card(ui: &mut egui::Ui, rr: &RuneReport, rune: &Rune, source: &Source) {
    ui.scope(|ui| {
        // Les runes en place s'effacent : l'œil va à ce qu'il faut déplacer.
        if matches!(source, Source::InPlace) {
            ui.multiply_opacity(0.45);
        }
        egui::Frame::group(ui.style())
            .stroke((1.5, source.color()))
            .corner_radius(6)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(CARD_WIDTH);
                    ui.set_height(CARD_HEIGHT);
                    ui.horizontal(|ui| {
                        ui.add(crate::set_icon(&rr.set, 20.0));
                        ui.strong(format!(
                            "Slot {} · {} {}* +{}",
                            rr.slot, rr.set, rune.stars, rune.upgrade
                        ));
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(main_text(rune)).strong().size(16.0));
                        if rune.upgrade < 15 {
                            ui.weak("→ +15");
                        }
                    });
                    if let Some(i) = rune.innate {
                        ui.weak(format!("{} (innée)", i.stat.value_text(i.value)));
                    }
                    for s in &rune.subs {
                        let mut text = s.stat.value_text(s.value);
                        if s.grind > 0.0 {
                            text.push_str(&format!(" (meule +{})", s.grind));
                        }
                        if s.gem {
                            text.push_str(" (gemme)");
                        }
                        ui.label(text);
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(format!(" {} ", source.label()))
                            .color(Color32::BLACK)
                            .background_color(source.color()),
                    );
                    if let Some(g) = &rr.grind {
                        ui.label(format!("Conseil : {g}"));
                    }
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
            ui.weak(format!("Slot {slot} · aucune rune"));
        });
}

/// Rune absente de l'export chargé : la ligne du rapport texte.
fn fallback(ui: &mut egui::Ui, rr: &RuneReport) {
    egui::Frame::group(ui.style())
        .stroke((1.5, GREY))
        .inner_margin(8)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(CARD_WIDTH);
                ui.set_height(CARD_HEIGHT);
                ui.horizontal(|ui| {
                    ui.add(crate::set_icon(&rr.set, 20.0));
                    ui.strong(format!(
                        "Slot {} · {} {}* +{}",
                        rr.slot, rr.set, rr.stars, rr.upgrade
                    ));
                });
                ui.label(&rr.main);
                ui.label(&rr.origin);
                if let Some(g) = &rr.grind {
                    ui.label(format!("Conseil : {g}"));
                }
            })
        });
}

fn order(ui: &mut egui::Ui, order: &TurnOrder, when: &str) {
    ui.label(format!(
        "Ordre des tours{when} (tick) : {}",
        report::turns_text(order)
    ));
    match &order.cut {
        Some(cut) => _ = ui.colored_label(RED, format!("Cut{when} : {cut}")),
        None => _ = ui.label(format!("Aucun cut{when}")),
    }
}
