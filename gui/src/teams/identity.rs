//! L'identité d'une équipe : nom, contenu, lead, donjon, cible, buffs.

use eframe::egui;
use swrayon::config::{Content, DamageTarget, TeamEntry};
use swrayon::dungeons::Dungeons;

use crate::widgets::optional_field;

pub fn grid(ui: &mut egui::Ui, t: &mut TeamEntry, dungeons: Option<&Dungeons>) {
    egui::Grid::new("identity").num_columns(2).show(ui, |ui| {
        ui.label("Name:");
        ui.text_edit_singleline(&mut t.name);
        ui.end_row();
        ui.label("Content:");
        egui::ComboBox::from_id_salt("content")
            .selected_text(content_text(t.content))
            .show_ui(ui, |ui| {
                for c in [
                    Content::Dungeon,
                    Content::Arena,
                    Content::Guild,
                    Content::General,
                    Content::Raid,
                ] {
                    ui.selectable_value(&mut t.content, c, content_text(c));
                }
            });
        ui.end_row();
        ui.label("Lead:");
        egui::ComboBox::from_id_salt("lead")
            .selected_text(t.lead.as_deref().unwrap_or("none"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut t.lead, None, "none");
                for m in &t.members {
                    ui.selectable_value(&mut t.lead, Some(m.clone()), m);
                }
            });
        ui.end_row();
        ui.label("Dungeon:");
        match dungeons {
            Some(d) => {
                egui::ComboBox::from_id_salt("dungeon")
                    .selected_text(t.dungeon.as_deref().unwrap_or("none"))
                    .height(400.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut t.dungeon, None, "none");
                        for f in &d.0 {
                            ui.selectable_value(&mut t.dungeon, Some(f.name.clone()), &f.name);
                        }
                    });
            }
            None => {
                ui.weak("click \"Update the bestiary\"");
            }
        }
        ui.end_row();
        ui.label("Target (HP, DEF):");
        ui.horizontal(|ui| {
            let mut hp = t.target.as_ref().map(|c| c.hp);
            let mut def = t.target.as_ref().and_then(|c| c.def);
            optional_field(ui, ui.make_persistent_id("target_hp"), &mut hp, 90.0);
            optional_field(ui, ui.make_persistent_id("target_def"), &mut def, 60.0);
            let target = (hp.is_some() || def.is_some()).then(|| DamageTarget {
                hp: hp.unwrap_or(0.0),
                def,
            });
            if target != t.target {
                t.target = target;
            }
            ui.weak("empty: the dungeon boss");
        });
        ui.end_row();
        ui.label("Preset:");
        ui.horizontal(|ui| {
            ui.checkbox(&mut t.preset, "Preset").on_hover_text(
                "Runes and artifacts are exclusive inside this team only, and members keep one \
                 build per team; unchecked: exclusive with monsters outside a team and with \
                 the other teams without a preset",
            );
            ui.label("low_hp:");
            optional_field(ui, ui.make_persistent_id("low_hp"), &mut t.low_hp, 50.0);
            ui.weak("% of max HP for a `low` turn (empty: 30)");
        });
        ui.end_row();
        ui.label("Buffs:");
        ui.horizontal(|ui| {
            ui.checkbox(&mut t.atk_buff, "ATK buff")
                .on_hover_text("+50 % of the total combat ATK for every member: counted in DMG");
            ui.checkbox(&mut t.after_boss, "Play after the boss")
                .on_hover_text("Every member's combat speed stays below the dungeon boss's");
        });
        ui.end_row();
    });
}

/// Une ligne de résumé du donjon choisi : trash le plus rapide, mini-boss, boss.
pub fn dungeon_summary(ui: &mut egui::Ui, t: &TeamEntry, dungeons: Option<&Dungeons>) {
    let Some(s) = t
        .dungeon
        .as_deref()
        .and_then(|n| dungeons?.floor(n))
        .and_then(|f| f.summary())
    else {
        return;
    };
    let trash = s.fastest_trash.map_or("—".into(), |v| v.to_string());
    let mini = s
        .mini_boss
        .as_ref()
        .map_or("—".into(), |e| format!("{} {}", e.name, e.spd));
    let b = &s.boss;
    ui.label(format!(
        "Trash {trash} · mini-boss {mini} · boss {} {}: {} HP, {} DEF, RES {} % (ACC capped at {} %)",
        b.name,
        b.spd,
        b.hp,
        b.def,
        b.res,
        b.res.saturating_sub(15)
    ));
}

fn content_text(c: Content) -> &'static str {
    match c {
        Content::Dungeon => "dungeon",
        Content::Arena => "arena",
        Content::Guild => "guild",
        Content::General => "general",
        Content::Raid => "raid",
    }
}
