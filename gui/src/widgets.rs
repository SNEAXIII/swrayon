//! Petits widgets partagés entre les onglets.

use std::fmt::Display;
use std::str::FromStr;

use eframe::egui;

/// Un champ texte pour une valeur facultative : vide = `None`. Un texte illisible est entouré de
/// rouge et `value` garde sa dernière valeur valide ; le texte se recale sur `value` quand elle
/// change ailleurs (autre monstre, réouverture).
pub fn optional_field<T: FromStr + Display + Copy>(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut Option<T>,
    width: f32,
) {
    let buffer_id = id.with("text");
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
