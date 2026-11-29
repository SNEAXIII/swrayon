//! Images SWARFARM, chargées à l'affichage et gardées en mémoire par egui.

use eframe::egui;

use crate::App;

const IMAGES: &str = "https://swarfarm.com/static/herders/images";

/// Icône carrée de `size` points.
fn icon(url: String, size: f32) -> egui::Image<'static> {
    egui::Image::new(url).fit_to_exact_size(egui::vec2(size, size))
}

/// Icône d'un set de rune (« Violent » → `runes/violent.png`).
pub fn set_icon(set: &str, size: f32) -> egui::Image<'static> {
    icon(format!("{IMAGES}/runes/{}.png", set.to_lowercase()), size)
}

impl App {
    /// Icône d'un monstre par son `master_id`, si le bestiaire la connaît.
    pub fn monster_icon(&self, master_id: u32, size: f32) -> Option<egui::Image<'static>> {
        let file = self.bestiary.as_ref()?.image(master_id)?;
        Some(icon(format!("{IMAGES}/monsters/{file}"), size))
    }

    /// Icône d'un monstre du compte par son `unit_id`.
    pub fn unit_icon(&self, unit_id: u64, size: f32) -> Option<egui::Image<'static>> {
        let m = self
            .account
            .as_ref()?
            .monsters
            .iter()
            .find(|m| m.unit_id == unit_id)?;
        self.monster_icon(m.master_id, size)
    }

    /// Icône d'un monstre des critères, par son nom (ou son `unit_id` s'il est écrit).
    pub fn entry_icon(
        &self,
        name: &str,
        unit_id: Option<u64>,
        size: f32,
    ) -> Option<egui::Image<'static>> {
        match unit_id {
            Some(id) => self.unit_icon(id, size),
            None => self.monster_icon(*self.bestiary.as_ref()?.find(name.trim()).first()?, size),
        }
    }
}
