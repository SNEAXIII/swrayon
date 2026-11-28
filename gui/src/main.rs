mod monsters;
mod result;
mod teams;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui;
use swrayon::bestiary::Bestiary;
use swrayon::config::{self, CriteriaFile, Mode};
use swrayon::dungeons::Dungeons;
use swrayon::export::{self, Account};
use swrayon::report::Report;
use swrayon::skills::Skills;

const BESTIARY: &str = "data/bestiary.json";
const SKILLS: &str = "data/skills.json";
const DUNGEONS: &str = "data/donjons.json";
const KEY_EXPORT: &str = "export";
/// Images SWARFARM, chargées à l'affichage et gardées en mémoire par egui.
const IMAGES: &str = "https://swarfarm.com/static/herders/images";
const KEY_CRITERIA: &str = "criteres";

fn main() -> eframe::Result {
    eframe::run_native(
        "swrayon",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(App::new(cc.storage)))
        }),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Monsters,
    Teams,
    Result,
}

/// Ce qu'un thread de travail renvoie.
enum Outcome {
    /// Le rapport, le `resultat.json` écrit, le temps de calcul et les avertissements.
    Computed(Result<(Report, PathBuf, Duration, Vec<String>), String>),
    Bestiary(Result<(Bestiary, Skills, Dungeons), String>),
}

/// Icône carrée de `size` points.
fn icon(url: String, size: f32) -> egui::Image<'static> {
    egui::Image::new(url).fit_to_exact_size(egui::vec2(size, size))
}

/// Icône d'un set de rune (« Violent » → `runes/violent.png`).
pub fn set_icon(set: &str, size: f32) -> egui::Image<'static> {
    icon(format!("{IMAGES}/runes/{}.png", set.to_lowercase()), size)
}

pub struct App {
    /// Les critères en cours d'édition ; `monstre` est dans l'ordre de priorité.
    pub criteria: CriteriaFile,
    pub criteria_path: Option<PathBuf>,
    pub export_path: Option<PathBuf>,
    pub account: Option<Account>,
    pub bestiary: Option<Bestiary>,
    /// Caches SWARFARM des skills et des donjons ; absents tant que `bestiaire` n'a pas tourné.
    pub skills: Option<Skills>,
    pub dungeons: Option<Dungeons>,
    pub report: Option<Report>,
    /// Le `resultat.json` écrit et le temps du dernier calcul, avec `report`.
    pub result_path: PathBuf,
    pub elapsed: Duration,
    pub error: Option<String>,
    /// Avertissements des critères au dernier calcul, en orange sous l'erreur.
    pub warnings: Vec<String>,
    tab: Tab,
    /// Le travail en cours (calcul ou bestiaire), un seul à la fois.
    job: Option<Receiver<Outcome>>,
    /// Filtres des listes de monstres : exclusions, et ajout dans l'onglet Monstres.
    exclusion_filter: String,
    monster_filter: String,
    /// Index dans `criteria.monstre` du monstre en cours d'édition.
    selected: Option<usize>,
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

    fn new(storage: Option<&dyn eframe::Storage>) -> Self {
        let get = |key| storage.and_then(|s| eframe::get_value::<Option<PathBuf>>(s, key)?);
        let mut app = App {
            criteria: CriteriaFile::default(),
            criteria_path: None,
            export_path: None,
            account: None,
            bestiary: None,
            skills: Skills::load(SKILLS).ok(),
            dungeons: Dungeons::load(DUNGEONS).ok(),
            report: None,
            result_path: PathBuf::new(),
            elapsed: Duration::ZERO,
            error: None,
            warnings: Vec::new(),
            tab: Tab::Monsters,
            job: None,
            exclusion_filter: String::new(),
            monster_filter: String::new(),
            selected: None,
        };
        match Bestiary::load(BESTIARY) {
            Ok(b) => app.bestiary = Some(b),
            Err(e) => app.error = Some(e),
        }
        match get(KEY_EXPORT).map_or_else(swrayon::default_export, Ok) {
            Ok(p) => app.set_export(p),
            Err(e) => app.error = Some(e),
        }
        if let Some(p) = get(KEY_CRITERIA) {
            app.open(p);
        }
        app
    }

    fn set_export(&mut self, path: PathBuf) {
        match export::load(&path) {
            Ok(a) => self.account = Some(a),
            Err(e) => {
                self.account = None;
                self.error = Some(e);
            }
        }
        self.export_path = Some(path);
        // Le rapport portait sur l'ancien export.
        self.report = None;
    }

    fn open(&mut self, path: PathBuf) {
        match config::read(&path) {
            Ok(mut c) => {
                // L'ordre de la liste est celui des priorités (sans priorité : à la fin, dans
                // l'ordre du fichier), comme `assign` les traite.
                c.monsters.sort_by_key(|m| m.priority.unwrap_or(i64::MAX));
                self.criteria = c;
                self.criteria_path = Some(path);
                self.report = None;
                self.selected = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Renumérote les priorités de 1 à N dans l'ordre de la liste, puis écrit le TOML. Sans
    /// chemin, demande où écrire. `false` si rien n'a été écrit.
    fn save(&mut self, ask: bool) -> bool {
        let path = match (&self.criteria_path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let dialog = rfd::FileDialog::new()
                    .add_filter("TOML", &["toml"])
                    .set_file_name("criteres.toml");
                let dialog = match self.criteria_path.as_deref().and_then(Path::parent) {
                    Some(dir) => dialog.set_directory(dir),
                    None => dialog,
                };
                match dialog.save_file() {
                    Some(p) => p,
                    None => return false,
                }
            }
        };
        for (i, m) in self.criteria.monsters.iter_mut().enumerate() {
            m.priority = Some(i as i64 + 1);
        }
        match config::write(&path, &self.criteria) {
            Ok(()) => {
                self.criteria_path = Some(path);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    fn compute(&mut self, ctx: &egui::Context) {
        let Some(export_path) = self.export_path.clone() else {
            self.error = Some("Choisissez d'abord un export".into());
            return;
        };
        if !self.save(false) {
            return;
        }
        let Some(criteria_path) = self.criteria_path.clone() else {
            return;
        };
        self.warnings.clear();
        self.spawn(ctx, move || {
            let start = Instant::now();
            Outcome::Computed(
                swrayon::compute(criteria_path, export_path, BESTIARY, false)
                    .map(|(r, _, path, warnings)| (r, path, start.elapsed(), warnings)),
            )
        });
    }

    fn update_bestiary(&mut self, ctx: &egui::Context) {
        self.spawn(ctx, || Outcome::Bestiary(swrayon::download_caches("data")));
    }

    fn spawn(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Outcome + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Le récepteur peut avoir disparu si la fenêtre est fermée : rien à faire.
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        self.job = Some(rx);
    }

    fn poll(&mut self) {
        let Some(rx) = &self.job else { return };
        let outcome = match rx.try_recv() {
            Ok(o) => o,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                self.error = Some("La tâche s'est arrêtée sans résultat".into());
                return;
            }
        };
        self.job = None;
        match outcome {
            Outcome::Computed(Ok((r, path, elapsed, warnings))) => {
                self.report = Some(r);
                self.warnings = warnings;
                self.result_path = path;
                self.elapsed = elapsed;
                self.tab = Tab::Result;
            }
            Outcome::Bestiary(Ok((b, s, d))) => {
                self.bestiary = Some(b);
                self.skills = Some(s);
                self.dungeons = Some(d);
            }
            Outcome::Computed(Err(e)) | Outcome::Bestiary(Err(e)) => self.error = Some(e),
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let busy = self.job.is_some();
        ui.horizontal(|ui| {
            ui.label("Export :");
            ui.label(path_text(self.export_path.as_deref()));
            if ui.button("Choisir…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
            {
                self.error = None;
                self.set_export(p);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Critères :");
            ui.label(path_text(self.criteria_path.as_deref()));
            if ui.button("Ouvrir…").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("TOML", &["toml"])
                    .pick_file()
            {
                self.error = None;
                self.open(p);
            }
            if ui.button("Nouveau").clicked() {
                self.error = None;
                self.criteria = CriteriaFile::default();
                self.criteria_path = None;
                self.report = None;
                self.selected = None;
            }
            if ui.button("Enregistrer").clicked() {
                self.error = None;
                self.save(false);
            }
            if ui.button("Enregistrer sous…").clicked() {
                self.error = None;
                self.save(true);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Mode :");
            egui::ComboBox::from_id_salt("mode")
                .selected_text(mode_text(self.criteria.mode))
                .show_ui(ui, |ui| {
                    for m in [Mode::Priority, Mode::Balanced] {
                        ui.selectable_value(&mut self.criteria.mode, m, mode_text(m));
                    }
                });
            ui.label("Seuil d'amélioration :");
            ui.add(egui::DragValue::new(&mut self.criteria.min_upgrade).range(0..=15));
            ui.label("Bonus de vitesse :");
            ui.add(
                egui::DragValue::new(&mut self.criteria.speed_bonus)
                    .range(0.0..=100.0)
                    .suffix(" %"),
            );
            ui.checkbox(&mut self.criteria.ehp_combat, "EHP en combat")
                .on_hover_text(
                    "Tours, guilde et lead dans EHP et EHP_D. Décoché : la fiche, comme SWOP.",
                );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Exclusions :");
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
            if let Some((name, _)) = monsters::picker_menu(
                ui,
                "Ajouter",
                self.account.as_ref(),
                self.bestiary.as_ref(),
                &mut self.exclusion_filter,
            ) && !self.criteria.excluded.contains(&name)
            {
                self.criteria.excluded.push(name);
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new("Calculer"))
                .clicked()
            {
                self.error = None;
                self.compute(ui.ctx());
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Mettre à jour le bestiaire"))
                .clicked()
            {
                self.error = None;
                self.update_bestiary(ui.ctx());
            }
            if self.job.is_some() {
                ui.spinner();
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(egui::Color32::RED, e);
        }
        for w in &self.warnings {
            ui.colored_label(egui::Color32::ORANGE, w);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        egui::Panel::top("barre").show(ui, |ui| {
            self.top_bar(ui);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Monsters, "Monstres");
                ui.selectable_value(&mut self.tab, Tab::Teams, "Équipes");
                ui.selectable_value(&mut self.tab, Tab::Result, "Résultat");
            });
        });
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Monsters => monsters::ui(ui, self),
            Tab::Teams => teams::ui(ui, self),
            Tab::Result => result::ui(ui, self),
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, KEY_EXPORT, &self.export_path);
        eframe::set_value(storage, KEY_CRITERIA, &self.criteria_path);
    }
}

fn path_text(path: Option<&Path>) -> String {
    path.map_or("(aucun)".into(), |p| p.display().to_string())
}

fn mode_text(mode: Mode) -> &'static str {
    match mode {
        Mode::Priority => "priorité",
        Mode::Balanced => "équilibré",
    }
}
