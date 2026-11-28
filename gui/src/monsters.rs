use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;
use std::str::FromStr;

use eframe::egui;
use swrayon::bestiary::Bestiary;
use swrayon::config::{self, MonsterEntry, Phenotype, RuneMode};
use swrayon::derived::Derived;
use swrayon::export::{Account, Monster, Stat};
use swrayon::skills::{Skill, Skills};
use swrayon::stats::{self, Sheet};

use crate::App;

/// Un champ de filtre et la liste des monstres du compte dont le nom (bestiaire) contient le
/// texte, sans tenir compte de la casse. Renvoie le nom et l'`unit_id` (seulement si le nom
/// désigne plusieurs exemplaires) du monstre cliqué.
pub fn monster_picker(
    ui: &mut egui::Ui,
    account: &Account,
    bestiary: &Bestiary,
    filter: &mut String,
) -> Option<(String, Option<u64>)> {
    ui.add(egui::TextEdit::singleline(filter).hint_text("Filtrer par nom"));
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
                        "{name} : {}, niveau {}, {}*, unit_id {}",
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
    ui.menu_button(label, |ui| {
        let (Some(account), Some(bestiary)) = (account, bestiary) else {
            ui.label("Chargez d'abord un export et le bestiaire.");
            return None;
        };
        let picked = monster_picker(ui, account, bestiary, filter);
        if picked.is_some() {
            ui.close();
        }
        picked
    })
    .inner
    .flatten()
}

pub fn ui(ui: &mut egui::Ui, app: &mut App) {
    egui::Panel::left("liste_monstres")
        .resizable(true)
        .show(ui, |ui| list(ui, app));
    let len = app.criteria.monsters.len();
    match app.selected.filter(|&i| i < len) {
        Some(i) => {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let entry = &mut app.criteria.monsters[i];
                let monster = match (&app.account, &app.bestiary) {
                    (Some(a), Some(b)) => export_monster(entry, a, b),
                    _ => None,
                };
                let skills = app.skills.as_ref();
                ui.push_id(i, |ui| editor(ui, i, entry, monster, skills));
            });
        }
        None => {
            ui.label("Sélectionnez un monstre dans la liste.");
        }
    }
}

enum Action {
    Swap(usize, usize),
    Remove(usize),
}

fn list(ui: &mut egui::Ui, app: &mut App) {
    ui.heading("Monstres");
    ui.label("Dans l'ordre de priorité.");
    if let Some((name, unit_id)) = picker_menu(
        ui,
        "Ajouter",
        app.account.as_ref(),
        app.bestiary.as_ref(),
        &mut app.monster_filter,
    ) {
        app.criteria.monsters.push(MonsterEntry {
            name,
            unit_id,
            ..MonsterEntry::default()
        });
        app.selected = Some(app.criteria.monsters.len() - 1);
    }
    ui.separator();
    let icons: Vec<_> = app
        .criteria
        .monsters
        .iter()
        .map(|m| app.entry_icon(&m.name, m.unit_id, 24.0))
        .collect();
    let monsters = &app.criteria.monsters;
    let mut action = None;
    let mut selected = app.selected;
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, m) in monsters.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(i > 0, egui::Button::new("▲").small())
                    .on_hover_text("Plus prioritaire")
                    .clicked()
                {
                    action = Some(Action::Swap(i, i - 1));
                }
                if ui
                    .add_enabled(i + 1 < monsters.len(), egui::Button::new("▼").small())
                    .on_hover_text("Moins prioritaire")
                    .clicked()
                {
                    action = Some(Action::Swap(i, i + 1));
                }
                if ui.small_button("×").on_hover_text("Supprimer").clicked() {
                    action = Some(Action::Remove(i));
                }
                if let Some(img) = icons[i].clone() {
                    ui.add(img);
                }
                let text = match m.unit_id {
                    Some(id) => format!("{}. {} ({id})", i + 1, m.name),
                    None => format!("{}. {}", i + 1, m.name),
                };
                if ui.selectable_label(selected == Some(i), text).clicked() {
                    selected = Some(i);
                }
            });
        }
    });
    app.selected = selected;
    let monsters = &mut app.criteria.monsters;
    // La sélection suit le monstre déplacé.
    let follow = |s: usize, a: usize, b: usize| {
        if s == a {
            b
        } else if s == b {
            a
        } else {
            s
        }
    };
    match action {
        Some(Action::Swap(i, j)) => {
            monsters.swap(i, j);
            app.selected = app.selected.map(|s| follow(s, i, j));
        }
        Some(Action::Remove(i)) => {
            app.criteria.remove_monster(i);
            app.selected = match app.selected {
                Some(s) if s == i => None,
                Some(s) if s > i => Some(s - 1),
                s => s,
            };
        }
        None => {}
    }
}

/// Le monstre de l'export qu'une entrée désigne : son `unit_id`, sinon le premier qui porte
/// son nom.
fn export_monster<'a>(
    entry: &MonsterEntry,
    account: &'a Account,
    bestiary: &Bestiary,
) -> Option<&'a Monster> {
    match entry.unit_id {
        Some(id) => account.monsters.iter().find(|m| m.unit_id == id),
        None => {
            let ids = bestiary.find(entry.name.trim());
            account.monsters.iter().find(|m| ids.contains(&m.master_id))
        }
    }
}

/// La liste « Skill pour DMG » : les skills du monstre avec formule et montées ; passifs et
/// formules refusées grisés, avec la raison au survol.
fn skill_choice(ui: &mut egui::Ui, m: &mut MonsterEntry, mon: &Monster, skills: &Skills) {
    let default = config::default_damage_slot(mon, skills);
    let text = |slot: Option<u8>| match slot {
        Some(s) => format!("S{s}"),
        None => format!(
            "par défaut ({})",
            default.map_or("aucun".into(), |s| format!("S{s}"))
        ),
    };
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
                    Some("passif".to_string())
                } else {
                    s.formula().err()
                };
                let label = format!(
                    "S{slot} {} — {} (montées +{:.0} %)",
                    s.name,
                    s.multiplier_formula,
                    s.damage_bonus(level(s)) * 100.0
                );
                ui.add_enabled_ui(refused.is_none(), |ui| {
                    ui.selectable_value(&mut m.skill, Some(slot), label)
                        .on_disabled_hover_text(refused.unwrap_or_default());
                });
            }
        });
}

/// Une case facultative d'une table `min`/`max`/`poids` du TOML.
fn map_cell(ui: &mut egui::Ui, id: egui::Id, map: &mut BTreeMap<String, f64>, key: &str) {
    let mut value = map.get(key).copied();
    optional_field(ui, id, &mut value, 60.0);
    match value {
        Some(v) => map.insert(key.to_string(), v),
        None => map.remove(key),
    };
}

fn editor(
    ui: &mut egui::Ui,
    index: usize,
    m: &mut MonsterEntry,
    monster: Option<&Monster>,
    skills: Option<&Skills>,
) {
    egui::Grid::new("identite").num_columns(2).show(ui, |ui| {
        ui.label("Nom :");
        ui.text_edit_singleline(&mut m.name);
        ui.end_row();
        ui.label("unit_id :");
        optional_field(ui, ui.make_persistent_id("unit_id"), &mut m.unit_id, 160.0);
        ui.end_row();
        ui.label("Priorité :");
        ui.label(format!("{} (ordre de la liste)", index + 1));
        ui.end_row();
        ui.label("Phénotype :");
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
        ui.label("Runage :");
        egui::ComboBox::from_id_salt("runage")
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
        ui.label("ticks_max :");
        optional_field(
            ui,
            ui.make_persistent_id("ticks_max"),
            &mut m.ticks_max,
            60.0,
        );
        ui.end_row();
        ui.label("Caps du donjon :");
        ui.horizontal(|ui| {
            ui.checkbox(&mut m.cap_acc, "Capper l'accu").on_hover_text(
                "ACC min = RES max des ennemis du donjon de l'équipe − 15 ; poids ACC ignoré",
            );
            ui.checkbox(&mut m.cap_crit, "Capper le crit").on_hover_text(
                "CR min pour 100 % contre tous les ennemis du donjon (lead CR, +15 si avantage                  d'élément sur tous) ; poids CR ignoré",
            );
            ui.checkbox(&mut m.cap_boss, "Boss seulement")
                .on_hover_text("Les deux caps visent le boss au lieu du pire ennemi du donjon");
        });
        ui.end_row();
        ui.label("Skill pour DMG :");
        match (monster, skills) {
            (Some(mon), Some(s)) => skill_choice(ui, m, mon, s),
            _ => {
                ui.weak("chargez l'export et lancez « Mettre à jour le bestiaire »");
            }
        }
        ui.end_row();
    });

    ui.separator();
    ui.strong("Combinaisons de sets");
    let mut removed_combo = None;
    // Pièces d'un set par son nom (2 si inconnu, comme `stats::set_pieces`).
    let pieces = |name: &str| stats::set_id(name).map_or(2, stats::set_pieces);
    for (ci, combo) in m.sets.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            let mut removed_set = None;
            let total: usize = combo.iter().map(|s| pieces(s)).sum();
            // Place pour chaque set : 6 runes moins les autres sets de la combinaison.
            let rooms: Vec<usize> = combo
                .iter()
                .map(|s| 6 - (total - pieces(s)).min(6))
                .collect();
            for (si, set) in combo.iter_mut().enumerate() {
                let room = rooms[si];
                egui::ComboBox::from_id_salt(("set", ci, si))
                    .selected_text(set.as_str())
                    .show_ui(ui, |ui| {
                        for &(id, name, n) in stats::SETS {
                            // Intangible complète déjà n'importe quel set : `resolve` le refuse.
                            if id != stats::INTANGIBLE && n <= room {
                                ui.selectable_value(set, name.to_string(), name);
                            }
                        }
                    });
                if ui
                    .small_button("−")
                    .on_hover_text("Retirer ce set")
                    .clicked()
                {
                    removed_set = Some(si);
                }
            }
            if let Some(si) = removed_set {
                combo.remove(si);
            }
            // Energy, un set de 2 : il ne reste de la place qu'avec 2 runes libres.
            if ui
                .add_enabled(total + 2 <= 6, egui::Button::new("+").small())
                .on_hover_text("Ajouter un set")
                .on_disabled_hover_text("Plus de place : 6 runes")
                .clicked()
            {
                combo.push(stats::SETS[0].1.to_string());
            }
            if ui.button("Supprimer la combinaison").clicked() {
                removed_combo = Some(ci);
            }
        });
    }
    if let Some(ci) = removed_combo {
        m.sets.remove(ci);
    }
    if ui.button("+ combinaison").clicked() {
        m.sets.push(vec![stats::SETS[0].1.to_string()]);
    }

    ui.separator();
    ui.strong("Main stats");
    for (label, slot) in [
        ("Slot 2", &mut m.slot2),
        ("Slot 4", &mut m.slot4),
        ("Slot 6", &mut m.slot6),
    ] {
        ui.horizontal_wrapped(|ui| {
            let mut imposed = slot.is_some();
            if ui
                .checkbox(&mut imposed, format!("{label} : imposer"))
                .on_hover_text(
                    "Décoché : celles du phénotype, sinon toutes. Coché sans aucune case : \
                     toutes, même avec un phénotype.",
                )
                .changed()
            {
                *slot = imposed.then(Vec::new);
            }
            if let Some(names) = slot {
                for s in Stat::ALL {
                    let mut on = names.iter().any(|n| n == s.name());
                    if ui.checkbox(&mut on, s.name()).changed() {
                        if on {
                            names.push(s.name().to_string());
                        } else {
                            names.retain(|n| n != s.name());
                        }
                    }
                }
            }
        });
    }

    ui.separator();
    ui.strong("Stats de fiche");
    ui.label("Case vide : pas de contrainte.");
    egui::Grid::new("fiche").num_columns(4).show(ui, |ui| {
        ui.label("");
        ui.label("min");
        ui.label("max");
        ui.label("poids");
        ui.end_row();
        let base = ui.scope_id();
        for f in Sheet::ALL {
            ui.label(f.name());
            for (col, map) in [
                ("min", &mut m.min),
                ("max", &mut m.max),
                ("poids", &mut m.weights),
            ] {
                map_cell(ui, base.with((col, f.name())), map, f.name());
            }
            ui.end_row();
        }
        // Stats de combat (tours, guilde, lead) : minimum et poids, pas de maximum.
        for d in Derived::ALL {
            ui.label(d.name());
            map_cell(ui, base.with(("min", d.name())), &mut m.min, d.name());
            ui.weak("—");
            map_cell(ui, base.with(("poids", d.name())), &mut m.weights, d.name());
            ui.end_row();
        }
    });

    ui.separator();
    ui.strong("Vitesses fixes");
    ui.label("Une par ligne : « Nom >= 170 ».");
    let mut removed = None;
    for (k, text) in m.speed_tune.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.text_edit_singleline(text);
            if ui.small_button("−").clicked() {
                removed = Some(k);
            }
        });
    }
    if let Some(k) = removed {
        m.speed_tune.remove(k);
    }
    if ui.small_button("+").clicked() {
        m.speed_tune.push(format!("{} >= ", m.name.trim()));
    }
}

/// Un champ texte pour une valeur facultative : vide = `None`. Un texte illisible est entouré de
/// rouge et `value` garde sa dernière valeur valide ; le texte se recale sur `value` quand elle
/// change ailleurs (autre monstre, réouverture).
pub fn optional_field<T: FromStr + Display + Copy>(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut Option<T>,
    width: f32,
) {
    let buffer_id = id.with("texte");
    let shown = value.map_or(String::new(), |v| v.to_string());
    // (texte saisi, valeur affichée quand il a été saisi)
    let mut text = ui
        .data(|d| d.get_temp::<(String, String)>(buffer_id))
        .filter(|(_, synced)| *synced == shown)
        .map_or_else(|| shown.clone(), |(t, _)| t);
    let response = ui.add(
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(width),
    );
    match parse::<T>(&text) {
        Some(v) => *value = v,
        None => {
            ui.painter().rect_stroke(
                response.rect,
                2.0,
                egui::Stroke::new(1.5, egui::Color32::RED),
                egui::StrokeKind::Outside,
            );
        }
    }
    let synced = value.map_or(String::new(), |v| v.to_string());
    ui.data_mut(|d| d.insert_temp(buffer_id, (text, synced)));
}

/// `Some(None)` si vide, `Some(Some(v))` si lisible (virgule décimale acceptée, pas de lettres),
/// `None` sinon.
fn parse<T: FromStr>(text: &str) -> Option<Option<T>> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        Some(None)
    } else if text.contains(char::is_alphabetic) {
        // `f64` lirait « inf » et « NaN ».
        None
    } else {
        text.parse().ok().map(Some)
    }
}

fn rune_mode_text(r: Option<RuneMode>) -> &'static str {
    match r {
        None => "(du phénotype, sinon optimiser)",
        Some(RuneMode::Optimize) => "optimiser",
        Some(RuneMode::Keep) => "garder",
        Some(RuneMode::Neglect) => "négliger",
    }
}

fn phenotype_text(p: Option<Phenotype>) -> &'static str {
    match p {
        None => "(aucun)",
        Some(Phenotype::Nuker) => "nuker",
        Some(Phenotype::SwiftNuker) => "swift nuker",
        Some(Phenotype::Trash) => "trash",
        Some(Phenotype::TrashSpeed) => "trash speed",
    }
}
