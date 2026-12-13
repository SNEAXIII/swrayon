//! L'identité d'un monstre : nom, phénotype, mode des runes, caps de donjon, skill pour DMG.

use eframe::egui;
use swrayon::config::{self, Focus, HpState, MonsterEntry, Phenotype, RuneMode};
use swrayon::export::Monster;
use swrayon::skills::{Skill, Skills};

use crate::widgets::optional_field;

pub fn grid(
    ui: &mut egui::Ui,
    index: usize,
    m: &mut MonsterEntry,
    monster: Option<&Monster>,
    skills: Option<&Skills>,
) {
    egui::Grid::new("identity").num_columns(2).show(ui, |ui| {
        ui.label("Name:");
        ui.text_edit_singleline(&mut m.name);
        ui.end_row();
        ui.label("unit_id:");
        optional_field(ui, ui.make_persistent_id("unit_id"), &mut m.unit_id, 160.0);
        ui.end_row();
        ui.label("Priority:");
        ui.label(format!("{} (list order)", index + 1));
        ui.end_row();
        ui.label("Focus:");
        ui.horizontal(|ui| {
            focus_combo(ui, "focus", &mut m.focus);
            if m.missing_focus() {
                ui.colored_label(egui::Color32::LIGHT_RED, "required to optimize");
            }
        });
        ui.end_row();
        ui.label("Phenotype:");
        egui::ComboBox::from_id_salt("phenotype")
            .selected_text(phenotype_text(m.phenotype))
            .show_ui(ui, |ui| {
                for p in [
                    None,
                    Some(Phenotype::Nuker),
                    Some(Phenotype::SwiftNuker),
                    Some(Phenotype::Trash),
                    Some(Phenotype::TrashSpeed),
                ] {
                    ui.selectable_value(&mut m.phenotype, p, phenotype_text(p));
                }
            });
        ui.end_row();
        ui.label("Rune mode:");
        egui::ComboBox::from_id_salt("rune_mode")
            .selected_text(rune_mode_text(m.rune_mode))
            .show_ui(ui, |ui| {
                for r in [
                    None,
                    Some(RuneMode::Optimize),
                    Some(RuneMode::Keep),
                    Some(RuneMode::Neglect),
                ] {
                    ui.selectable_value(&mut m.rune_mode, r, rune_mode_text(r));
                }
            });
        ui.end_row();
        ui.label("ticks_max:");
        optional_field(
            ui,
            ui.make_persistent_id("ticks_max"),
            &mut m.ticks_max,
            60.0,
        );
        ui.end_row();
        ui.label("Dungeon caps:");
        ui.horizontal(|ui| {
            ui.checkbox(&mut m.cap_acc, "Cap accuracy").on_hover_text(
                "Min ACC = max RES of the team's dungeon enemies − 15; the ACC weight stops at the cap",
            );
            ui.checkbox(&mut m.cap_crit, "Cap crit").on_hover_text(
                "Min CR for 100 % against every dungeon enemy (lead CR, +15 with element advantage on all of them); the CR weight stops at the cap",
            );
            ui.checkbox(&mut m.cap_boss, "Boss only")
                .on_hover_text("Both caps target the boss instead of the worst dungeon enemy");
        });
        ui.end_row();
        ui.label("Crit:");
        ui.checkbox(&mut m.assume_crit, "Assume crit").on_hover_text(
            "DMG always crits (× (1 + CD)); unchecked: average damage × (1 + CR × CD), CR capped at 100 %",
        );
        ui.end_row();
        ui.label("DMG caster HP:");
        egui::ComboBox::from_id_salt("hp")
            .selected_text(hp_text(m.hp))
            .show_ui(ui, |ui| {
                for h in [None, Some(HpState::Full), Some(HpState::Low)] {
                    ui.selectable_value(&mut m.hp, h, hp_text(h));
                }
            });
        ui.end_row();
        ui.label("DMG target HP:");
        egui::ComboBox::from_id_salt("target_hp")
            .selected_text(target_hp_text(m.target_hp))
            .show_ui(ui, |ui| {
                for h in [None, Some(HpState::Full), Some(HpState::Low)] {
                    ui.selectable_value(&mut m.target_hp, h, target_hp_text(h));
                }
            })
            .response
            .on_hover_text(
                "Optimizer only, for every hit: artifact CD against high/low HP targets and \
                 formulas on the target's current HP. The combat simulation follows real HP.",
            );
        ui.end_row();
        ui.label("Proposals:");
        ui.horizontal(|ui| {
            optional_field(ui, ui.make_persistent_id("proposals"), &mut m.proposals, 40.0);
            ui.weak("builds with different artifacts in the report (empty: 1)");
        });
        ui.end_row();
        ui.label("DMG skill:");
        match (monster, skills) {
            (Some(mon), Some(s)) => skill_choice(ui, m, mon, s),
            _ => {
                ui.weak("load the export and click \"Update the bestiary\"");
            }
        }
        ui.end_row();
    });
}

/// Le choix du focus ; `None` : aucun, refusé pour un monstre à optimiser.
pub fn focus_combo(ui: &mut egui::Ui, id: &str, focus: &mut Option<Focus>) {
    let text = |f: Option<Focus>| f.map_or("none", Focus::name);
    egui::ComboBox::from_id_salt(id)
        .selected_text(text(*focus))
        .show_ui(ui, |ui| {
            ui.selectable_value(focus, None, text(None));
            for f in Focus::ALL {
                ui.selectable_value(focus, Some(f), f.name())
                    .on_hover_text(match f {
                        Focus::Dmg => "Default weight: DMG 3",
                        Focus::Ehp => "Default weight: EHP 3",
                        Focus::Spd => "Default weight: SPD 1",
                        Focus::Mixed => "Default weights: DMG 1, EHP 1, SPD 1",
                    });
            }
        });
}

/// La liste « Skill pour DMG » : les skills du monstre avec formule et montées ; passifs et
/// formules refusées grisés, avec la raison au survol.
fn skill_choice(ui: &mut egui::Ui, m: &mut MonsterEntry, mon: &Monster, skills: &Skills) {
    let default = config::default_damage_slot(mon, skills);
    let text = |slot: Option<u8>| match slot {
        Some(s) => format!("S{s}"),
        None => format!(
            "default ({})",
            default.map_or("none".into(), |s| format!("S{s}"))
        ),
    };
    // Les skills comptent au niveau max, quel que soit leur niveau dans l'export.
    let level = |s: &Skill| {
        mon.skills
            .iter()
            .find(|(id, _)| *id == s.com2us_id)
            .map_or(1, |&(_, l)| l)
    };
    egui::ComboBox::from_id_salt("skill")
        .selected_text(text(m.skill))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut m.skill, None, text(None));
            for s in mon.skills.iter().filter_map(|&(id, _)| skills.get(id)) {
                let Ok(slot) = u8::try_from(s.slot) else {
                    continue;
                };
                let refused = if s.passive {
                    Some("passive".to_string())
                } else {
                    s.formula().err()
                };
                let below = if level(s) < s.max_level() {
                    format!(", export lv {}/{}", level(s), s.max_level())
                } else {
                    String::new()
                };
                let label = format!(
                    "S{slot} {} — {} (skill-ups +{:.0} % at max{below})",
                    s.name,
                    s.multiplier_formula,
                    s.damage_bonus(s.max_level()) * 100.0
                );
                ui.add_enabled_ui(refused.is_none(), |ui| {
                    ui.selectable_value(&mut m.skill, Some(slot), label)
                        .on_disabled_hover_text(refused.unwrap_or_default());
                });
            }
        });
}

fn hp_text(h: Option<HpState>) -> &'static str {
    match h {
        None => "(full)",
        Some(HpState::Full) => "full",
        Some(HpState::Low) => "low (team low_hp %)",
    }
}

fn target_hp_text(h: Option<HpState>) -> &'static str {
    match h {
        None => "(full)",
        Some(HpState::Full) => "full",
        Some(HpState::Low) => "low (team low_hp %, default 30)",
    }
}

fn rune_mode_text(r: Option<RuneMode>) -> &'static str {
    match r {
        None => "(from the phenotype, otherwise optimize)",
        Some(RuneMode::Optimize) => "optimize",
        Some(RuneMode::Keep) => "keep",
        Some(RuneMode::Neglect) => "neglect",
    }
}

fn phenotype_text(p: Option<Phenotype>) -> &'static str {
    match p {
        None => "(none)",
        Some(Phenotype::Nuker) => "nuker",
        Some(Phenotype::SwiftNuker) => "swift nuker",
        Some(Phenotype::Trash) => "trash",
        Some(Phenotype::TrashSpeed) => "trash speed",
    }
}
