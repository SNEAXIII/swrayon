//! La barre du haut : fichiers, réglages globaux, exclusions, calcul.

use std::path::Path;
use std::time::Duration;

use eframe::egui;
use swrayon::config::Mode;
use swrayon::search::{PROGRESS, STOP};

use crate::{App, picker};

impl App {
    pub(crate) fn top_bar(&mut self, ui: &mut egui::Ui) {
        self.files_row(ui);
        self.settings_row(ui);
        self.excluded_row(ui);
        self.actions_row(ui);
        if let Some(e) = &self.error {
            ui.colored_label(egui::Color32::RED, e);
        }
        for w in &self.warnings {
            ui.colored_label(egui::Color32::ORANGE, w);
        }
        if let Some(n) = &self.notice {
            ui.weak(n);
        }
    }

    fn files_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Export:");
            ui.label(path_text(self.export_path.as_deref()));
            if ui.button("Choose…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
            {
                self.error = None;
                self.set_export(p);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Criteria:");
            ui.label(path_text(self.criteria_path.as_deref()));
            if ui.button("Open…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("TOML", &["toml"])
                    .pick_file()
            {
                self.error = None;
                self.open(p);
            }
            if ui.button("New").clicked() {
                self.error = None;
                self.new_criteria();
            }
            if ui.button("Save").clicked() {
                self.error = None;
                self.save(false);
            }
            if ui.button("Save as…").clicked() {
                self.error = None;
                self.save(true);
            }
            if ui
                .button("Quick save")
                .on_hover_text(
                    "Save a timestamped copy of the criteria (and of the last result) in \
                     snapshots/, next to the TOML; the open file is not touched",
                )
                .clicked()
            {
                self.error = None;
                self.notice = None;
                self.quick_save();
            }
        });
    }

    fn settings_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Mode:");
            egui::ComboBox::from_id_salt("mode")
                .selected_text(mode_text(self.criteria.mode))
                .show_ui(ui, |ui| {
                    for m in [Mode::Priority, Mode::Balanced] {
                        ui.selectable_value(&mut self.criteria.mode, m, mode_text(m));
                    }
                });
            ui.label("Min upgrade:");
            ui.add(egui::DragValue::new(&mut self.criteria.min_upgrade).range(0..=15));
            ui.label("Speed bonus:");
            ui.add(
                egui::DragValue::new(&mut self.criteria.speed_bonus)
                    .range(0.0..=100.0)
                    .suffix(" %"),
            );
            ui.checkbox(&mut self.criteria.ehp_combat, "Combat EHP")
                .on_hover_text(
                    "Towers, guild and lead in EHP and EHP_D. Unchecked: the sheet, like SWOP.",
                );
            ui.label("Time limit:");
            let mut minutes = self.criteria.time_limit.unwrap_or(0.0);
            let drag = egui::DragValue::new(&mut minutes)
                .range(0.0..=1440.0)
                .speed(0.5)
                .suffix(" min")
                .custom_formatter(|v, _| {
                    if v > 0.0 {
                        format!("{v}")
                    } else {
                        "none".into()
                    }
                });
            if ui
                .add(drag)
                .on_hover_text("Past the limit, the computation returns the best found (0 = none).")
                .changed()
            {
                self.criteria.time_limit = (minutes > 0.0).then_some(minutes);
            }
        });
    }

    fn excluded_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Excluded:");
            let mut removed = None;
            for (i, name) in self.criteria.excluded.iter().enumerate() {
                if ui.small_button(format!("{name} ×")).clicked() {
                    removed = Some(i);
                }
            }
            if let Some(i) = removed {
                self.criteria.excluded.remove(i);
            }
            // Un nom exclut tous ses exemplaires : l'`unit_id` ne sert pas.
            if let Some((name, _)) = picker::picker_menu(
                ui,
                "Add",
                self.account.as_ref(),
                self.bestiary.as_ref(),
                &mut self.exclusion_filter,
            ) && !self.criteria.excluded.contains(&name)
            {
                self.criteria.excluded.push(name);
            }
        });
    }

    fn actions_row(&mut self, ui: &mut egui::Ui) {
        let busy = self.job.is_some();
        // Un monstre à optimiser sans poids : le calcul serait refusé.
        let unweighted: Vec<String> = self
            .criteria
            .monsters
            .iter()
            .filter(|m| m.missing_weights())
            .map(|m| m.name.clone())
            .collect();
        ui.horizontal(|ui| {
            let compute =
                ui.add_enabled(!busy && unweighted.is_empty(), egui::Button::new("Compute"));
            if !unweighted.is_empty() {
                let why = format!("No weight: {}", unweighted.join(", "));
                compute.clone().on_disabled_hover_text(&why);
                ui.colored_label(egui::Color32::LIGHT_RED, why);
            }
            if compute.clicked() {
                self.error = None;
                self.compute(ui.ctx());
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Update the bestiary"))
                .clicked()
            {
                self.error = None;
                self.update_bestiary(ui.ctx());
            }
            if busy
                && ui
                    .button("Stop")
                    .on_hover_text("Stops the search and keeps the best build found so far")
                    .clicked()
            {
                STOP.request_stop();
            }
            if self.job.is_some() {
                self.progress_bar(ui);
            }
        });
    }

    /// La barre de l'étape en cours (« Teshar 2/5 · 43 % · 12 s · best 85.3 ») ; animée tant que
    /// sa taille n'est pas connue (passes préalables, première page d'un téléchargement).
    fn progress_bar(&self, ui: &mut egui::Ui) {
        let line = PROGRESS.line(self.started.elapsed());
        let fraction = PROGRESS.fraction();
        let bar = egui::ProgressBar::new(fraction.unwrap_or(0.0))
            .desired_width(ui.available_width().min(500.0))
            .text(line.unwrap_or_else(|| "Working…".into()))
            .animate(fraction.is_none());
        ui.add(bar);
        // Le thread de travail ne redessine qu'à la fin : la barre se rafraîchit d'elle-même.
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }
}

fn path_text(path: Option<&Path>) -> String {
    path.map_or("(none)".into(), |p| p.display().to_string())
}

fn mode_text(mode: Mode) -> &'static str {
    match mode {
        Mode::Priority => "priority",
        Mode::Balanced => "balanced",
    }
}
