//! Choix d'un monstre du compte, filtré par nom.

use std::collections::HashMap;

use eframe::egui;
use swrayon::bestiary::Bestiary;
use swrayon::config;
use swrayon::export::{Account, Monster};

/// Un champ de filtre et la liste des monstres du compte dont le nom (bestiaire) contient le
/// texte, sans tenir compte de la casse. Renvoie le nom et l'`unit_id` (seulement si le nom
/// désigne plusieurs exemplaires) du monstre cliqué.
pub fn monster_picker(
    ui: &mut egui::Ui,
    account: &Account,
    bestiary: &Bestiary,
    filter: &mut String,
) -> Option<(String, Option<u64>)> {
    ui.add(egui::TextEdit::singleline(filter).hint_text("Filter by name"));
    let names: HashMap<u32, &str> = bestiary
        .0
        .iter()
        .map(|e| (e.com2us_id, e.name.as_str()))
        .collect();
    let needle = filter.trim().to_lowercase();
    // Exemplaires par nom, filtre ou pas : un nom en double reste en double.
    let mut copies: HashMap<String, usize> = HashMap::new();
    let mut rows: Vec<(&str, String, &Monster)> = Vec::new();
    for m in &account.monsters {
        let Some(&name) = names.get(&m.master_id) else {
            continue;
        };
        let key = name.to_lowercase();
        *copies.entry(key.clone()).or_default() += 1;
        if key.contains(&needle) {
            rows.push((name, key, m));
        }
    }
    rows.sort_by(|a, b| {
        a.0.cmp(b.0)
            .then(b.2.level.cmp(&a.2.level))
            .then(b.2.stars.cmp(&a.2.stars))
    });
    let mut picked = None;
    let row_height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().max_height(300.0).show_rows(
        ui,
        row_height,
        rows.len(),
        |ui, range| {
            for (name, key, m) in &rows[range] {
                let double = copies.get(key).is_some_and(|&n| n > 1);
                let text = if double {
                    format!(
                        "{name}: {}, level {}, {}*, unit_id {}",
                        config::element_name(m.element),
                        m.level,
                        m.stars,
                        m.unit_id
                    )
                } else {
                    name.to_string()
                };
                if ui.selectable_label(false, text).clicked() {
                    picked = Some((name.to_string(), double.then_some(m.unit_id)));
                }
            }
        },
    );
    picked
}

/// Un bouton `label` qui ouvre `monster_picker` dans un menu, refermé au choix.
pub fn picker_menu(
    ui: &mut egui::Ui,
    label: &str,
    account: Option<&Account>,
    bestiary: Option<&Bestiary>,
    filter: &mut String,
) -> Option<(String, Option<u64>)> {
    // Par défaut un menu se ferme à tout clic, même dans le champ de filtre : seulement dehors.
    let config = egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(label)
        .config(config)
        .ui(ui, |ui| {
            let (Some(account), Some(bestiary)) = (account, bestiary) else {
                ui.label("Load an export and the bestiary first.");
                return None;
            };
            let picked = monster_picker(ui, account, bestiary, filter);
            if picked.is_some() {
                ui.close();
            }
            picked
        })
        .1
        .and_then(|r| r.inner)
}
