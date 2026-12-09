//! La vue tableau, comme SWOP : une ligne par rune, une colonne par stat, tri par en-tête.

use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use swrayon::coherence;
use swrayon::export::{Rune, Stat};
use swrayon::stats;

use super::{GOLD, Row, Sort, SortKey, color, pct, rarity};

/// Colonnes de subs, dans l'ordre de SWOP.
const SUBS: [Stat; 11] = {
    use Stat::*;
    [AtkPct, Atk, DefPct, Def, HpPct, Hp, Spd, Acc, Res, Cr, Cd]
};

/// Colonnes fixes avant les subs, et leur tri.
const HEAD: [(&str, Option<SortKey>); 14] = [
    ("", None),
    ("Location", None),
    ("Set", None),
    ("Slot", None),
    ("Lvl", Some(SortKey::Level)),
    ("Quality", None),
    ("Archetype", None),
    ("Coh", Some(SortKey::Coherence)),
    ("Value", Some(SortKey::Value)),
    ("Pot", Some(SortKey::Potential)),
    ("Rank", Some(SortKey::Rank)),
    ("Verdict", Some(SortKey::Verdict)),
    ("Main", None),
    ("Innate", None),
];

/// Un en-tête cliquable : trie sur sa colonne, un second clic inverse le sens.
fn header(ui: &mut egui::Ui, name: &str, key: Option<SortKey>, sort: &mut Sort) {
    let Some(key) = key else {
        ui.strong(name);
        return;
    };
    let on = sort.key == key;
    let arrow = match (on, sort.desc) {
        (false, _) => "",
        (true, true) => " ⬇",
        (true, false) => " ⬆",
    };
    let text = RichText::new(format!("{name}{arrow}")).strong();
    if ui.selectable_label(on, text).clicked() {
        if on {
            sort.desc = !sort.desc;
        } else {
            *sort = Sort { key, desc: true };
        }
    }
}

/// Une case de sub : valeur sans meule, meule en doré entre crochets, gemme marquée.
fn sub_cell(ui: &mut egui::Ui, rune: &Rune, stat: Stat) {
    let Some(s) = rune.subs.iter().find(|s| s.stat == stat) else {
        ui.weak("-");
        return;
    };
    // Sur une ligne : « 23 +6 ◆ », comme en jeu.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(format!("{}", s.value - s.grind));
        if s.grind > 0.0 {
            ui.colored_label(GOLD, format!("+{}", s.grind));
        }
        if s.gem {
            ui.colored_label(Color32::from_rgb(59, 201, 254), "◆")
                .on_hover_text("Gemmed");
        }
    });
}

pub fn show(ui: &mut egui::Ui, rows: &[Row], sort: &mut Sort) {
    egui::ScrollArea::horizontal().show(ui, |ui| {
        // Pas de retour à la ligne : une cellule longue (« Ancient Legend ») élargit sa colonne
        // au lieu de déborder sur la ligne du dessous.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        TableBuilder::new(ui)
            .striped(true)
            .columns(Column::auto(), HEAD.len() + SUBS.len())
            .column(Column::remainder())
            .header(22.0, |mut h| {
                for (name, key) in HEAD {
                    h.col(|ui| header(ui, name, key, sort));
                }
                for s in SUBS {
                    h.col(|ui| header(ui, s.name(), Some(SortKey::Stat(s)), sort));
                }
                h.col(|ui| {
                    ui.strong("Gem / grinds");
                });
            })
            .body(|body| {
                body.rows(30.0, rows.len(), |mut line| {
                    let row = &rows[line.index()];
                    let (v, r) = (row.v, row.r);
                    line.col(|ui| super::cards::rune_icon(ui, r, 28.0));
                    let lock = if r.locked { " 🔒" } else { "" };
                    let (rarity_name, rarity_color) = rarity(r);
                    let main = stats::projected_main(r);
                    let cells: [RichText; 13] = [
                        format!("{}{lock}", row.place).into(),
                        stats::set_name(r.set_id).unwrap_or("?").into(),
                        r.slot.to_string().into(),
                        format!("+{}", r.upgrade).into(),
                        RichText::new(format!(
                            "{}{rarity_name}",
                            if r.ancient { "Ancient " } else { "" }
                        ))
                        .color(rarity_color),
                        v.archetype.map_or("—", |a| a.name()).into(),
                        pct(v.coherence).into(),
                        pct(v.value).into(),
                        pct(v.potential).into(),
                        pct(v.rank).into(),
                        RichText::new(format!(
                            "{}{}",
                            v.verdict.name(),
                            if v.fast { " ⚡" } else { "" }
                        ))
                        .color(color(v.verdict)),
                        main.stat.value_text(main.value).into(),
                        r.innate
                            .map(|i| i.stat.value_text(i.value))
                            .unwrap_or_default()
                            .into(),
                    ];
                    for text in cells {
                        line.col(|ui| {
                            ui.label(text);
                        });
                    }
                    for s in SUBS {
                        line.col(|ui| sub_cell(ui, r, s));
                    }
                    line.col(|ui| {
                        let tips: Vec<String> = v
                            .gem
                            .iter()
                            .map(|g| g.text())
                            .chain(
                                (!v.grinds.is_empty()).then(|| coherence::grinds_text(&v.grinds)),
                            )
                            .collect();
                        ui.label(tips.join(" · "));
                    });
                });
            });
    });
}
