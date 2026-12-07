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
            rank: PCT,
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

    /// Le panneau, en trois colonnes comme SWOP.
    pub fn panel(&mut self, ui: &mut egui::Ui) {
        let stats_list: Vec<(Stat, String)> = Stat::ALL
            .iter()
            .map(|&s| (s, s.name().to_string()))
            .collect();
        ui.columns(3, |c| {
            let sets: Vec<(u8, String)> = stats::SETS
                .iter()
                .map(|s| (s.0, s.1.to_string()))
                .collect();
            multi(&mut c[0], "Set", &mut self.set, &sets);
            let slots: Vec<(u8, String)> = (1..=6).map(|s| (s, s.to_string())).collect();
            multi(&mut c[0], "Slot", &mut self.slot, &slots);
            multi(&mut c[0], "Main stat", &mut self.main, &stats_list);
            multi(&mut c[0], "Innate", &mut self.innate, &stats_list);
            multi(&mut c[0], "Substats", &mut self.subs, &stats_list);
            let rarities: Vec<(u8, String)> = (1..=5)
                .map(|q| (q, RARITY[usize::from(q) - 1].0.to_string()))
                .collect();
            multi(&mut c[0], "Quality", &mut self.rarity, &rarities);

            span(&mut c[1], "Stars", &mut self.stars, 6.0);
            span(&mut c[1], "Level", &mut self.level, 15.0);
            span(&mut c[1], "Coherence %", &mut self.coherence, PCT.1);
            span(&mut c[1], "Value %", &mut self.value, PCT.1);
            span(&mut c[1], "Potential %", &mut self.potential, PCT.1);
            span(&mut c[1], "Rank %", &mut self.rank, 100.0);

            let verdicts: Vec<(Verdict, String)> = Verdict::ALL
                .iter()
                .map(|&v| (v, v.name().to_string()))
                .collect();
            multi(&mut c[2], "Verdict", &mut self.verdict, &verdicts);
            let archetypes: Vec<(Archetype, String)> = Archetype::ALL
                .iter()
                .map(|&a| (a, a.name().to_string()))
                .collect();
            multi(&mut c[2], "Archetype", &mut self.archetype, &archetypes);
            c[2].horizontal(|ui| {
                ui.radio_value(&mut self.can_serve, false, "Best");
                ui.radio_value(&mut self.can_serve, true, "Can serve, value ≥")
                    .on_hover_text("Runes worth at least this value in the archetype, even if another one suits them better");
                ui.add(
                    egui::DragValue::new(&mut self.serve_min)
                        .range(0.0..=200.0)
                        .suffix(" %"),
                );
            });
            tri(&mut c[2], "Equipped", &mut self.equipped);
            tri(&mut c[2], "Locked", &mut self.locked);
            tri(&mut c[2], "Ancient", &mut self.ancient);
            tri(&mut c[2], "Gemmed", &mut self.gemmed);
            tri(&mut c[2], "Grinded", &mut self.grinded);
            c[2].horizontal(|ui| {
                ui.label("Set content");
                egui::ComboBox::from_id_salt("content")
                    .selected_text(self.content.map_or("Any", |x| x.name()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.content, None, "Any");
                        for x in Content::ALL {
                            ui.selectable_value(&mut self.content, Some(x), x.name());
                        }
                    });
            });
            c[2].checkbox(&mut self.gemmable, "Gemmable now (+12, no gem)");
            c[2].checkbox(&mut self.grind_tip, "With a grind tip");
        });
    }
}

/// Choix multiple dans une liste déroulante à cases, avec NOT.
fn multi<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    m: &mut Multi<T>,
    options: &[(T, String)],
) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.toggle_value(&mut m.not, "NOT");
        let text = if m.items.is_empty() {
            "Any".to_string()
        } else {
            options
                .iter()
                .filter(|o| m.items.contains(&o.0))
                .map(|o| o.1.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        egui::ComboBox::from_id_salt(label)
            .selected_text(text)
            .width(180.0)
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
    });
}

/// Une plage min–max.
fn span(ui: &mut egui::Ui, label: &str, (lo, hi): &mut (f64, f64), max: f64) {
    ui.horizontal(|ui| {
        ui.label(label);
        let top = *hi;
        ui.add(egui::DragValue::new(lo).range(0.0..=top));
        ui.label("–");
        let bottom = *lo;
        ui.add(egui::DragValue::new(hi).range(bottom..=max));
    });
}

fn tri(ui: &mut egui::Ui, label: &str, t: &mut Tri) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.selectable_value(t, Tri::Any, "Any");
        ui.selectable_value(t, Tri::Yes, "Yes");
        ui.selectable_value(t, Tri::No, "No");
    });
}
