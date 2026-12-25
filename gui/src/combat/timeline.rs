//! Une vague en frise : l'en-tête, puis une carte par tour avec les PV après le tour.

use eframe::egui::{self, Color32, RichText};
use egui::collapsing_header::CollapsingState;
use swrayon::combat::{
    self as combat, ActiveEffect, HitLog, Target, TurnLog, WaveRun, WaveStatus, enemy_labels,
};

use super::Sim;
use crate::App;
use crate::result::{GREEN, GREY, ORANGE, RED};

/// Les noms d'une vague : alliés de l'équipe, ennemis numérotés comme dans le TOML.
struct Names<'a> {
    allies: Vec<&'a str>,
    /// `master_id` des icônes des ennemis de la vague.
    foes: &'a [Option<u32>],
    ally_icons: &'a [Option<u32>],
    labels: Vec<String>,
}

impl Names<'_> {
    fn name(&self, t: Target) -> &str {
        match t {
            Target::Ally(i) => self.allies.get(i).copied(),
            Target::Enemy(i) => self.labels.get(i).map(String::as_str),
        }
        .unwrap_or("?")
    }

    fn icon(&self, app: &App, t: Target, size: f32) -> Option<egui::Image<'static>> {
        match t {
            Target::Ally(i) => app.monster_icon((*self.ally_icons.get(i)?)?, size),
            Target::Enemy(i) => app.monster_icon((*self.foes.get(i)?)?, size),
        }
    }
}

/// Icône, ou à défaut les premières lettres du nom.
fn portrait(ui: &mut egui::Ui, app: &App, names: &Names, t: Target, size: f32) {
    match names.icon(app, t, size) {
        Some(img) => _ = ui.add(img),
        None => {
            let short: String = names.name(t).chars().take(3).collect();
            ui.add_sized([size, size], egui::Label::new(RichText::new(short).small()));
        }
    }
}

/// Une vague : pliée si réussie ou non calculée, dépliée si ratée.
pub fn wave(ui: &mut egui::Ui, app: &App, sim: &Sim, w: &WaveRun) {
    let enemies = w
        .wave
        .checked_sub(1)
        .and_then(|i| sim.floor.waves.get(i))
        .map(Vec::as_slice)
        .unwrap_or_default();
    let names = Names {
        allies: sim.allies.iter().map(|a| a.name.as_str()).collect(),
        foes: w
            .wave
            .checked_sub(1)
            .and_then(|i| sim.enemy_icons.get(i))
            .map_or(&[], Vec::as_slice),
        ally_icons: &sim.ally_icons,
        labels: enemy_labels(enemies.iter().map(|e| e.name.as_str())),
    };
    let failed = matches!(w.status, WaveStatus::Failed(_));
    let id = ui.make_persistent_id(("combat_wave", sim.team, &sim.floor.name, w.wave, failed));
    CollapsingState::load_with_default_open(ui.ctx(), id, failed)
        .show_header(ui, |ui| header(ui, app, &names, w))
        .body(|ui| {
            for t in &w.turns {
                turn(ui, app, sim, &names, enemies, t);
            }
            if let WaveStatus::Failed(f) = &w.status {
                ui.colored_label(RED, RichText::new(format!("Failed: {f}")).strong());
            }
            for warning in &w.warnings {
                ui.colored_label(ORANGE, format!("Warning: {warning}"));
            }
            if w.turns.is_empty() && w.warnings.is_empty() && !failed {
                ui.weak("No turn played");
            }
        });
}

fn header(ui: &mut egui::Ui, app: &App, names: &Names, w: &WaveRun) {
    ui.strong(format!("Wave {}", w.wave));
    for i in 0..names.labels.len() {
        let t = Target::Enemy(i);
        portrait(ui, app, names, t, 24.0);
        ui.label(names.name(t));
    }
    let (text, color) = match &w.status {
        WaveStatus::Cleared => ("cleared".to_string(), GREEN),
        WaveStatus::Failed(f) => (format!("failed: {f}"), RED),
        WaveStatus::NotComputed => ("not computed".to_string(), GREY),
    };
    ui.label(RichText::new(text).color(color).strong());
    if !w.margins.is_empty() {
        // La chance de nettoyer la vague malgré les jets de dégâts (variance des coups alliés).
        let rolls = if w.status == WaveStatus::Cleared {
            format!(
                " · damage rolls: {}",
                combat::percent(combat::clear_chance(&w.margins))
            )
        } else {
            String::new()
        };
        ui.weak(format!(
            "margin {}{rolls}",
            combat::margins_text(&w.margins)
        ))
        .on_hover_text(
            "Damage beyond each target's HP with average damage rolls (negative: HP left), \
                 ± one standard deviation of the rolls (±2.8 % per hit)",
        );
    }
}

fn turn(
    ui: &mut egui::Ui,
    app: &App,
    sim: &Sim,
    names: &Names,
    enemies: &[swrayon::dungeons::Enemy],
    t: &TurnLog,
) {
    let color = match t.actor {
        Target::Ally(_) => GREEN,
        Target::Enemy(_) => RED,
    };
    egui::Frame::group(ui.style())
        .stroke((1.5, color))
        .corner_radius(6)
        .inner_margin(6)
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(420.0));
            ui.horizontal(|ui| {
                ui.weak(format!("tick {}", t.tick));
                portrait(ui, app, names, t.actor, 28.0);
                ui.strong(names.name(t.actor));
                let skill = match (t.slot, &t.skill) {
                    (Some(s), Some(n)) => format!("S{s} {n}"),
                    (None, Some(n)) => n.clone(),
                    _ => "no attack".to_string(),
                };
                ui.label(skill);
                // Un skill sous son niveau max dans l'export est joué au max.
                if let (Target::Ally(i), Some(slot)) = (t.actor, t.slot)
                    && let Some(&(_, level, max)) = sim
                        .allies
                        .get(i)
                        .map(|a| a.skills_not_max())
                        .unwrap_or_default()
                        .iter()
                        .find(|(s, _, _)| *s == slot)
                {
                    badge(
                        ui,
                        format!("S{slot} lv {level}/{max} — simulated at max"),
                        ORANGE,
                    );
                }
                if let Some(target) = t.target {
                    ui.label("→");
                    portrait(ui, app, names, target, 20.0);
                    ui.label(names.name(target));
                }
            });
            for h in &t.hits {
                hit(ui, names, h, None);
            }
            for c in &t.together {
                let prefix = format!("with {} ({}):", c.ally_name, c.skill);
                for h in &c.hits {
                    hit(ui, names, h, Some(&prefix));
                }
            }
            if let Some(p) = &t.passive {
                let prefix = format!("passive {}:", p.skill);
                for h in &p.hits {
                    hit(ui, names, h, Some(&prefix));
                }
            }
            badges(ui, names, t);
            for w in &t.warnings {
                ui.colored_label(ORANGE, format!("Warning: {w}"));
            }
            hp_row(ui, app, sim, names, enemies, t);
        });
}

/// Une ligne de dégâts ; `prefix` : « passive Tempest: », « with Sabrina (Returning
/// Boomerang): ».
fn hit(ui: &mut egui::Ui, names: &Names, h: &HitLog, prefix: Option<&str>) {
    ui.horizontal_wrapped(|ui| {
        if let Some(p) = prefix {
            ui.weak(p);
        }
        ui.label(format!("{} takes", names.name(h.target)));
        ui.strong(h.damage.to_string());
        if h.hits.len() > 1 {
            let each: Vec<String> = h.hits.iter().map(u32::to_string).collect();
            ui.weak(format!("({})", each.join(" + ")));
        }
        if h.crit {
            ui.label(RichText::new("crit").color(ORANGE));
        }
        if h.glancing {
            ui.label(RichText::new("glancing").color(GREY));
        }
        ui.weak(format!("{} HP left", h.hp_left));
        if let Some(alert) = &h.alert {
            ui.colored_label(ORANGE, format!("[{alert}]"));
        }
    });
}

/// Une pastille : texte noir sur fond de couleur.
fn badge(ui: &mut egui::Ui, text: String, color: Color32) {
    ui.label(
        RichText::new(format!(" {text} "))
            .small()
            .color(Color32::BLACK)
            .background_color(color),
    );
}

/// Les effets posés par le tour et les gains de barre d'attaque.
fn badges(ui: &mut egui::Ui, names: &Names, t: &TurnLog) {
    if t.applied.is_empty() && t.atb.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for e in &t.applied {
            effect(ui, names, e);
        }
        for a in &t.atb {
            badge(
                ui,
                format!("+{}% bar {}", a.percent, names.name(a.holder)),
                Color32::from_rgb(110, 170, 235),
            );
        }
    });
}

fn effect(ui: &mut egui::Ui, names: &Names, e: &ActiveEffect) {
    let color = if e.kind.harmful() { ORANGE } else { GREEN };
    let text = format!("{} {} ({}t)", e.kind.label(), names.name(e.holder), e.turns);
    badge(ui, text, color);
}

/// Les PV après le tour : une barre sous l'icône de chaque allié, puis de chaque ennemi.
fn hp_row(
    ui: &mut egui::Ui,
    app: &App,
    sim: &Sim,
    names: &Names,
    enemies: &[swrayon::dungeons::Enemy],
    t: &TurnLog,
) {
    ui.horizontal(|ui| {
        let allies = t.allies_hp.iter().enumerate().map(|(i, hp)| {
            (
                Target::Ally(i),
                *hp,
                sim.allies.get(i).map_or(0, |a| a.max_hp),
            )
        });
        let foes = t
            .enemies_hp
            .iter()
            .enumerate()
            .map(|(i, hp)| (Target::Enemy(i), *hp, enemies.get(i).map_or(0, |e| e.hp)));
        for (k, (who, hp, max)) in allies.chain(foes).enumerate() {
            if k == t.allies_hp.len() {
                ui.separator();
            }
            ui.vertical(|ui| {
                portrait(ui, app, names, who, 18.0);
                hp_bar(ui, hp, max).on_hover_text(format!("{}: {hp} / {max}", names.name(who)));
            });
        }
    });
}

fn hp_bar(ui: &mut egui::Ui, hp: u32, max: u32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(46.0, 7.0), egui::Sense::hover());
    let fraction = if max == 0 {
        0.0
    } else {
        (hp as f32 / max as f32).clamp(0.0, 1.0)
    };
    let color = match fraction {
        f if f > 0.5 => GREEN,
        f if f > 0.25 => ORANGE,
        _ => RED,
    };
    ui.painter().rect_filled(rect, 2.0, Color32::from_gray(50));
    let filled = rect.with_max_x(rect.min.x + rect.width() * fraction);
    ui.painter().rect_filled(filled, 2.0, color);
    response
}
