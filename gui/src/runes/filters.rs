//! Les filtres de l'onglet Runes, comme ceux de SWOP : choix multiples avec NOT, plages, et
//! l'archétype en « meilleur » ou « peut servir ».

use eframe::egui;
use swrayon::coherence::{Archetype, Content, Verdict};
use swrayon::export::Stat;
use swrayon::stats;

use super::{RARITY, Row};

/// Un choix multiple : vide = tout passe ; `not` inverse.
pub struct Multi<T> {
    pub items: Vec<T>,
    pub not: bool,
}

impl<T> Default for Multi<T> {
    fn default() -> Self {
        Multi {
            items: vec![],
            not: false,
        }
    }
}

impl<T: Copy + PartialEq> Multi<T> {
    /// Un élément choisi vérifie `hit` (aucun avec NOT).
    fn any(&self, hit: impl Fn(T) -> bool) -> bool {
        self.items.is_empty() || self.items.iter().any(|&x| hit(x)) != self.not
    }

    /// Tous les éléments choisis vérifient `hit` (aucun avec NOT).
    fn all(&self, hit: impl Fn(T) -> bool) -> bool {
        self.items.is_empty()
            || if self.not {
                !self.items.iter().any(|&x| hit(x))
            } else {
                self.items.iter().all(|&x| hit(x))
            }
    }
}

/// Oui, non, ou peu importe.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tri {
    #[default]
    Any,
    Yes,
    No,
}

impl Tri {
    fn pass(self, b: bool) -> bool {
        match self {
            Tri::Any => true,
            Tri::Yes => b,
            Tri::No => !b,
        }
    }
}

pub struct Filters {
    pub search: String,
    pub set: Multi<u8>,
    pub slot: Multi<u8>,
    pub main: Multi<Stat>,
    pub innate: Multi<Stat>,
    /// La rune porte toutes ces subs (aucune avec NOT).
    pub subs: Multi<Stat>,
    pub rarity: Multi<u8>,
    pub verdict: Multi<Verdict>,
    pub archetype: Multi<Archetype>,
    /// Archétype « peut servir » (valeur ≥ `serve_min`) au lieu de « meilleur archétype ».
    pub can_serve: bool,
    /// En %.
    pub serve_min: f64,
    stars: (f64, f64),
    level: (f64, f64),
    /// En %, comme les colonnes.
    coherence: (f64, f64),
    value: (f64, f64),
    potential: (f64, f64),
    rank: (f64, f64),
    /// Équipée.
    equipped: Tri,
    locked: Tri,
    ancient: Tri,
    content: Option<Content>,
    gemmed: Tri,
    grinded: Tri,
    /// +12 sans gemme.
    gemmable: bool,
    /// Avec une meule proposée.
    grind_tip: bool,
}

const PCT: (f64, f64) = (0.0, 200.0);

impl Default for Filters {
    fn default() -> Self {
        Filters {
            search: String::new(),
            set: Multi::default(),
            slot: Multi::default(),
            main: Multi::default(),
            innate: Multi::default(),
            subs: Multi::default(),
            rarity: Multi::default(),
            verdict: Multi::default(),
            archetype: Multi::default(),
            can_serve: false,
            serve_min: 50.0,
            stars: (1.0, 6.0),
            level: (0.0, 15.0),
            coherence: PCT,
            value: PCT,
            potential: PCT,
            // Un rang ne dépasse pas 100 % (et le champ plafonne à 100).
            rank: (0.0, 100.0),
            equipped: Tri::Any,
            locked: Tri::Any,
            ancient: Tri::Any,
            content: None,
            gemmed: Tri::Any,
            grinded: Tri::Any,
            gemmable: false,
            grind_tip: false,
        }
    }
}

fn within((lo, hi): (f64, f64), x: f64) -> bool {
    lo - 1e-9 <= x && x <= hi + 1e-9
}

impl Filters {
    pub fn pass(&self, row: &Row) -> bool {
        let (v, r) = (row.v, row.r);
        let search = self.search.trim().to_lowercase();
        let has_sub = |s: Stat| r.subs.iter().any(|x| x.stat == s);
        let archetype = |a: Archetype| {
            if self.can_serve {
                v.value_in(a).is_some_and(|x| x * 100.0 >= self.serve_min)
            } else {
                v.archetype == Some(a)
            }
        };
        (search.is_empty()
            || r.id.to_string().contains(&search)
            || row.place.to_lowercase().contains(&search))
            && self.set.any(|x| x == r.set_id)
            && self.slot.any(|x| x == r.slot)
            && self.main.any(|x| x == r.main.stat)
            && self.innate.any(|x| r.innate.is_some_and(|i| i.stat == x))
            && self.subs.all(has_sub)
            && self.rarity.any(|x| x == r.rarity)
            && self.verdict.any(|x| x == v.verdict)
            && self.archetype.any(archetype)
            && within(self.stars, f64::from(r.stars))
            && within(self.level, f64::from(r.upgrade))
            && within(self.coherence, v.coherence * 100.0)
            && within(self.value, v.value * 100.0)
            && within(self.potential, v.potential * 100.0)
            && within(self.rank, v.rank * 100.0)
            && self.equipped.pass(r.owner.is_some())
            && self.locked.pass(r.locked)
            && self.ancient.pass(r.ancient)
            && self.content.is_none_or(|c| c.has(r.set_id))
            && self.gemmed.pass(r.subs.iter().any(|s| s.gem))
            && self.grinded.pass(r.subs.iter().any(|s| s.grind > 0.0))
            && (!self.gemmable || (r.upgrade >= 12 && !r.subs.iter().any(|s| s.gem)))
            && (!self.grind_tip || !v.grinds.is_empty())
    }

    /// Nombre de filtres actifs (hors recherche), pour le bouton « Filters ».
    pub fn active(&self) -> usize {
        let d = Filters::default();
        [
            !self.set.items.is_empty(),
            !self.slot.items.is_empty(),
            !self.main.items.is_empty(),
            !self.innate.items.is_empty(),
            !self.subs.items.is_empty(),
            !self.rarity.items.is_empty(),
            !self.verdict.items.is_empty(),
            !self.archetype.items.is_empty(),
            self.stars != d.stars,
            self.level != d.level,
            self.coherence != d.coherence,
            self.value != d.value,
            self.potential != d.potential,
            self.rank != d.rank,
            self.equipped != Tri::Any,
            self.locked != Tri::Any,
            self.ancient != Tri::Any,
            self.content.is_some(),
            self.gemmed != Tri::Any,
            self.grinded != Tri::Any,
            self.gemmable,
            self.grind_tip,
        ]
        .iter()
        .filter(|&&on| on)
        .count()
    }

    /// Le panneau, en trois colonnes titrées comme SWOP.
    pub fn panel(&mut self, ui: &mut egui::Ui) {
        let stats_list: Vec<(Stat, String)> = Stat::ALL
            .iter()
            .map(|&s| (s, s.name().to_string()))
            .collect();
        let sets: Vec<(u8, String)> = stats::SETS.iter().map(|s| (s.0, s.1.to_string())).collect();
        let slots: Vec<(u8, String)> = (1..=6).map(|s| (s, s.to_string())).collect();
        let rarities: Vec<(u8, String)> = (1..=5)
            .map(|q| (q, RARITY[usize::from(q) - 1].0.to_string()))
            .collect();
        let verdicts: Vec<(Verdict, String)> = Verdict::ALL
            .iter()
            .map(|&v| (v, v.name().to_string()))
            .collect();
        let archetypes: Vec<(Archetype, String)> = Archetype::ALL
            .iter()
            .map(|&a| (a, a.name().to_string()))
            .collect();

        ui.columns(3, |c| {
            heading(&mut c[0], "Rune");
            grid(&mut c[0], "filters_rune", |ui| {
                multi(ui, "Set", &mut self.set, &sets);
                multi(ui, "Slot", &mut self.slot, &slots);
                multi(ui, "Main stat", &mut self.main, &stats_list);
                multi(ui, "Innate", &mut self.innate, &stats_list);
                multi(ui, "Substats", &mut self.subs, &stats_list);
                multi(ui, "Quality", &mut self.rarity, &rarities);
                ui.label("Set content");
                ui.label("");
                egui::ComboBox::from_id_salt("content")
                    .selected_text(self.content.map_or_else(any, |x| x.name().into()))
                    .width(COMBO_WIDTH)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.content, None, "Any");
                        for x in Content::ALL {
                            ui.selectable_value(&mut self.content, Some(x), x.name());
                        }
                    });
                ui.end_row();
            });

            heading(&mut c[1], "Values");
            grid(&mut c[1], "filters_values", |ui| {
                span(ui, "Stars", &mut self.stars, 6.0);
                span(ui, "Level", &mut self.level, 15.0);
                span(ui, "Coherence %", &mut self.coherence, PCT.1);
                span(ui, "Value %", &mut self.value, PCT.1);
                span(ui, "Potential %", &mut self.potential, PCT.1);
                span(ui, "Rank %", &mut self.rank, 100.0);
            });
            heading(&mut c[1], "Gems & grinds");
            grid(&mut c[1], "filters_upgrades", |ui| {
                tri(ui, "Gemmed", &mut self.gemmed);
                tri(ui, "Grinded", &mut self.grinded);
            });
            c[1].checkbox(&mut self.gemmable, "Gemmable now (+12, no gem)");
            c[1].checkbox(&mut self.grind_tip, "With a grind tip");

            heading(&mut c[2], "Verdict");
            grid(&mut c[2], "filters_verdict", |ui| {
                multi(ui, "Verdict", &mut self.verdict, &verdicts);
                multi(ui, "Archetype", &mut self.archetype, &archetypes);
                ui.label("");
                ui.label("");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.can_serve, false, "Best");
                    ui.radio_value(&mut self.can_serve, true, "Can serve, value ≥")
                        .on_hover_text("Runes worth at least this value in the archetype, even if another one suits them better");
                    ui.add_enabled(
                        self.can_serve,
                        egui::DragValue::new(&mut self.serve_min)
                            .range(0.0..=200.0)
                            .suffix(" %"),
                    );
                });
                ui.end_row();
            });
            heading(&mut c[2], "State");
            grid(&mut c[2], "filters_state", |ui| {
                tri(ui, "Equipped", &mut self.equipped);
                tri(ui, "Locked", &mut self.locked);
                tri(ui, "Ancient", &mut self.ancient);
            });
        });
    }
}

const COMBO_WIDTH: f32 = 180.0;

/// « Any » en grisé : rien n'est filtré.
fn any() -> egui::WidgetText {
    egui::RichText::new("Any").weak().into()
}

/// Titre d'une colonne ou d'un groupe.
fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).strong());
}

/// Grille alignée : libellé, bouton NOT, valeur.
fn grid(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(3)
        .spacing([8.0, 4.0])
        .show(ui, add);
    ui.add_space(4.0);
}

/// Choix multiple dans une liste déroulante à cases, avec NOT. Une ligne de grille.
fn multi<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    m: &mut Multi<T>,
    options: &[(T, String)],
) {
    ui.label(label);
    let not = egui::Button::selectable(
        m.not,
        if m.not {
            egui::RichText::new("NOT")
                .small()
                .color(ui.visuals().error_fg_color)
        } else {
            egui::RichText::new("NOT").small()
        },
    )
    .frame_when_inactive(true);
    if ui
        .add(not)
        .on_hover_text("Exclude the chosen values instead of keeping them")
        .clicked()
    {
        m.not = !m.not;
    }
    let text: egui::WidgetText = if m.items.is_empty() {
        any()
    } else {
        let names = options
            .iter()
            .filter(|o| m.items.contains(&o.0))
            .map(|o| o.1.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if m.not {
            egui::RichText::new(names)
                .color(ui.visuals().error_fg_color)
                .into()
        } else {
            names.into()
        }
    };
    egui::ComboBox::from_id_salt(label)
        .selected_text(text)
        .width(COMBO_WIDTH)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            for (x, name) in options {
                let mut on = m.items.contains(x);
                if ui.checkbox(&mut on, name).changed() {
                    if on {
                        m.items.push(*x);
                    } else {
                        m.items.retain(|y| y != x);
                    }
                }
            }
        });
    ui.end_row();
}

/// Une plage min–max. Une ligne de grille.
fn span(ui: &mut egui::Ui, label: &str, (lo, hi): &mut (f64, f64), max: f64) {
    ui.label(label);
    ui.horizontal(|ui| {
        let top = *hi;
        ui.add(egui::DragValue::new(lo).range(0.0..=top));
        ui.label("–");
        let bottom = *lo;
        ui.add(egui::DragValue::new(hi).range(bottom..=max));
    });
    ui.end_row();
}

/// Oui, non, ou peu importe. Une ligne de grille.
fn tri(ui: &mut egui::Ui, label: &str, t: &mut Tri) {
    ui.label(label);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.selectable_value(t, Tri::Any, "Any");
        ui.selectable_value(t, Tri::Yes, "Yes");
        ui.selectable_value(t, Tri::No, "No");
    });
    ui.end_row();
}
