//! L'onglet Runes : le verdict de cohérence de chaque rune, en cartes comme en jeu ou en tableau
//! comme SWOP, avec les filtres de SWOP plus l'archétype.

pub(crate) mod cards;
mod filters;
mod table;

use std::collections::HashMap;

use eframe::egui::{self, Color32};
use swrayon::coherence::{self, Archetype, RuneVerdict, Verdict};
use swrayon::export::{Rune, Stat};

use crate::App;
use crate::result::{GREEN, GREY, ORANGE, RED};
use filters::Filters;

/// Les meules en jeu : doré.
pub(crate) const GOLD: Color32 = Color32::from_rgb(232, 186, 40);

/// Rareté 1 à 5 : nom du fond SWARFARM et couleur du texte (celles de SWARFARM).
const RARITY: [(&str, Color32); 5] = [
    ("Normal", Color32::from_rgb(220, 220, 220)),
    ("Magic", Color32::from_rgb(4, 210, 94)),
    ("Rare", Color32::from_rgb(59, 201, 254)),
    ("Hero", Color32::from_rgb(214, 110, 246)),
    ("Legend", Color32::from_rgb(239, 159, 36)),
];

pub(crate) fn rarity(rune: &Rune) -> (&'static str, Color32) {
    rank_rarity(rune.rarity)
}

/// Nom et couleur d'un rang 1 à 5 (rune ou artefact), ramené dans 1 à 5.
pub(crate) fn rank_rarity(rank: u8) -> (&'static str, Color32) {
    RARITY[usize::from(rank.clamp(1, 5)) - 1]
}

fn color(v: Verdict) -> Color32 {
    match v {
        Verdict::Keep => GREEN,
        Verdict::Gem | Verdict::Grind => ORANGE,
        Verdict::Sell | Verdict::Replace => RED,
        Verdict::Undecided => GREY,
        Verdict::Upgrade => Color32::from_rgb(110, 170, 235),
    }
}

fn pct(x: f64) -> String {
    format!("{:.0} %", x * 100.0)
}

/// Une rune affichée : son verdict, la rune, et son emplacement (« Inventory » ou le monstre).
pub struct Row<'a> {
    pub v: &'a RuneVerdict,
    pub r: &'a Rune,
    pub place: String,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortKey {
    Verdict,
    Value,
    Potential,
    Coherence,
    Rank,
    Level,
    /// La valeur d'une sub ou de l'innée, meule comprise.
    Stat(Stat),
}

impl SortKey {
    const MENU: [SortKey; 6] = [
        SortKey::Verdict,
        SortKey::Value,
        SortKey::Potential,
        SortKey::Coherence,
        SortKey::Rank,
        SortKey::Level,
    ];

    fn name(self) -> &'static str {
        match self {
            SortKey::Verdict => "Verdict",
            SortKey::Value => "Value",
            SortKey::Potential => "Potential",
            SortKey::Coherence => "Coherence",
            SortKey::Rank => "Rank",
            SortKey::Level => "Level",
            SortKey::Stat(s) => s.name(),
        }
    }

    fn of(self, row: &Row) -> f64 {
        match self {
            // Verdict d'abord, puis valeur.
            SortKey::Verdict | SortKey::Value => row.v.value,
            SortKey::Potential => row.v.potential,
            SortKey::Coherence => row.v.coherence,
            SortKey::Rank => row.v.rank,
            SortKey::Level => f64::from(row.r.upgrade),
            SortKey::Stat(s) => row
                .r
                .subs
                .iter()
                .find(|x| x.stat == s)
                .map(|x| x.value)
                .or(row.r.innate.filter(|i| i.stat == s).map(|i| i.value))
                .unwrap_or(-1.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Sort {
    pub key: SortKey,
    pub desc: bool,
}

/// L'état de l'onglet : seuil, filtres, tri, vue, et les verdicts calculés une fois par export et
/// seuil.
pub struct RunesTab {
    /// Potentiel de vente, en %.
    sell: f64,
    /// Les runes les plus rapides de chaque slot, jamais vendues.
    fast: usize,
    /// `None` : à recalculer (nouvel export ou nouveau seuil).
    verdicts: Option<Vec<RuneVerdict>>,
    filters: Filters,
    show_filters: bool,
    table: bool,
    sort: Sort,
}

impl Default for RunesTab {
    fn default() -> Self {
        RunesTab {
            sell: 90.0,
            fast: 10,
            verdicts: None,
            filters: Filters::default(),
            show_filters: true,
            table: false,
            sort: Sort {
                key: SortKey::Verdict,
                desc: true,
            },
        }
    }
}

impl RunesTab {
    /// À appeler quand l'export change.
    pub fn invalidate(&mut self) {
        self.verdicts = None;
    }
}

pub fn ui(ui: &mut egui::Ui, app: &mut App) {
    let App {
        account,
        bestiary,
        runes: tab,
        ..
    } = app;
    let Some(account) = account else {
        ui.label("Load an export");
        return;
    };
    toolbar(ui, tab);
    if tab.show_filters {
        egui::Frame::group(ui.style()).show(ui, |ui| tab.filters.panel(ui));
    }
    let (sell, fast) = (tab.sell / 100.0, tab.fast);
    let verdicts = tab
        .verdicts
        .get_or_insert_with(|| coherence::evaluate(account, sell, fast));
    let names: HashMap<u64, String> = account
        .monsters
        .iter()
        .map(|m| {
            let name = bestiary.as_ref().and_then(|b| b.name(m.master_id));
            (
                m.unit_id,
                name.map_or_else(|| m.unit_id.to_string(), str::to_string),
            )
        })
        .collect();
    let runes: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let mut rows: Vec<Row> = verdicts
        .iter()
        .map(|v| {
            let r = runes[&v.rune_id];
            let place = r
                .owner
                .map_or_else(|| "Inventory".to_string(), |id| names[&id].clone());
            Row { v, r, place }
        })
        .filter(|row| tab.filters.pass(row))
        .collect();
    let sort = tab.sort;
    rows.sort_by(|a, b| {
        let first = if sort.key == SortKey::Verdict {
            a.v.verdict.cmp(&b.v.verdict)
        } else {
            std::cmp::Ordering::Equal
        };
        let (x, y) = (sort.key.of(a), sort.key.of(b));
        first.then(if sort.desc {
            y.total_cmp(&x)
        } else {
            x.total_cmp(&y)
        })
    });

    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{} runes:", rows.len()));
        for v in Verdict::ALL {
            let n = rows.iter().filter(|r| r.v.verdict == v).count();
            ui.colored_label(color(v), format!("{} {n}", v.name()));
        }
    });
    ui.separator();
    if tab.table {
        table::show(ui, &rows, &mut tab.sort);
    } else {
        cards::show(ui, &rows);
    }
}

/// Un préréglage : son nom, et ce qu'il pose sur des filtres vides.
type Preset = (&'static str, fn(&mut Filters));

/// Seuil, vue, recherche, tri, préréglages.
fn toolbar(ui: &mut egui::Ui, tab: &mut RunesTab) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Sell under potential");
        let drag = egui::DragValue::new(&mut tab.sell)
            .range(0.0..=200.0)
            .suffix(" %");
        if ui.add(drag).changed() {
            tab.invalidate();
        }
        ui.label("⚡ keep top SPD per slot");
        let drag = egui::DragValue::new(&mut tab.fast).range(0..=1000);
        let hint = "The runes with the most SPD in their substats are never sold, per slot (ties included)";
        if ui.add(drag).on_hover_text(hint).changed() {
            tab.invalidate();
        }
        ui.separator();
        ui.selectable_value(&mut tab.table, false, "Cards");
        ui.selectable_value(&mut tab.table, true, "Table");
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut tab.filters.search)
                .hint_text("Search: rune id or monster")
                .desired_width(180.0),
        );
        ui.label("Sort");
        egui::ComboBox::from_id_salt("sort")
            .selected_text(tab.sort.key.name())
            .show_ui(ui, |ui| {
                for k in SortKey::MENU {
                    ui.selectable_value(&mut tab.sort.key, k, k.name());
                }
            });
        let arrow = if tab.sort.desc { "⬇" } else { "⬆" };
        if ui.button(arrow).on_hover_text("Sort direction").clicked() {
            tab.sort.desc = !tab.sort.desc;
        }
        ui.separator();
        let n = tab.filters.active();
        let label = if n > 0 {
            format!("Filters ({n})")
        } else {
            "Filters".to_string()
        };
        ui.toggle_value(&mut tab.show_filters, label)
            .on_hover_text("Show or hide the filters; the number counts the active ones");
        let presets: [Preset; 4] = [
            ("To sell", |f| {
                f.verdict.items = vec![Verdict::Sell, Verdict::Replace]
            }),
            ("Gems to place", |f| f.verdict.items = vec![Verdict::Gem]),
            ("Leo runes", |f| {
                f.archetype.items = vec![Archetype::SlowNuker, Archetype::SlowTank];
                f.can_serve = true;
            }),
            ("Clear", |_| {}),
        ];
        for (name, apply) in presets {
            if ui.button(name).clicked() {
                let search = std::mem::take(&mut tab.filters.search);
                tab.filters = Filters::default();
                tab.filters.search = search;
                apply(&mut tab.filters);
            }
        }
    });
}
