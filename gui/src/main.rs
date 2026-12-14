mod combat;
mod files;
mod icons;
mod jobs;
mod monsters;
mod picker;
mod result;
mod runes;
mod teams;
mod top_bar;
mod widgets;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui;
use swrayon::bestiary::Bestiary;
use swrayon::config::CriteriaFile;
use swrayon::dungeons::Dungeons;
use swrayon::export::Account;
use swrayon::report::Report;
use swrayon::skills::Skills;

const BESTIARY: &str = "data/bestiary.json";
const SKILLS: &str = "data/skills.json";
const KEY_EXPORT: &str = "export";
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
    Combat,
    Runes,
}

pub struct App {
    /// Les critères en cours d'édition ; `monsters` est dans l'ordre de priorité.
    pub criteria: CriteriaFile,
    pub criteria_path: Option<PathBuf>,
    pub export_path: Option<PathBuf>,
    pub account: Option<Account>,
    pub bestiary: Option<Bestiary>,
    /// Caches SWARFARM des skills et des donjons ; absents tant que `bestiary` n'a pas tourné.
    pub skills: Option<Skills>,
    pub dungeons: Option<Dungeons>,
    pub report: Option<Report>,
    /// Le `result.json` écrit et le temps du dernier calcul, avec `report`.
    pub result_path: PathBuf,
    pub elapsed: Duration,
    pub error: Option<String>,
    /// Avertissements des critères au dernier calcul, en orange sous l'erreur.
    pub warnings: Vec<String>,
    /// Le dernier message sans gravité (quick save écrit), sous les avertissements.
    pub notice: Option<String>,
    tab: Tab,
    /// Le travail en cours (calcul ou bestiaire), un seul à la fois.
    job: Option<Receiver<jobs::Outcome>>,
    /// Début du travail en cours, pour la durée affichée dans la barre de progression.
    started: Instant,
    /// Filtres des listes de monstres : exclusions, et ajout dans l'onglet Monstres.
    exclusion_filter: String,
    monster_filter: String,
    /// Index dans `criteria.monsters` du monstre en cours d'édition.
    selected: Option<usize>,
    /// L'onglet Runes : seuil, filtres et verdicts de cohérence.
    runes: runes::RunesTab,
    /// L'onglet Combat : équipe, source des runes et dernier run.
    combat: combat::CombatTab,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        egui::Panel::top("bar").show(ui, |ui| {
            self.top_bar(ui);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Monsters, "Monsters");
                ui.selectable_value(&mut self.tab, Tab::Teams, "Teams");
                ui.selectable_value(&mut self.tab, Tab::Result, "Result");
                ui.selectable_value(&mut self.tab, Tab::Combat, "Combat");
                ui.selectable_value(&mut self.tab, Tab::Runes, "Runes");
            });
        });
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Monsters => monsters::ui(ui, self),
            Tab::Teams => teams::ui(ui, self),
            Tab::Result => result::ui(ui, self),
            Tab::Combat => combat::ui(ui, self),
            Tab::Runes => runes::ui(ui, self),
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, KEY_EXPORT, &self.export_path);
        eframe::set_value(storage, KEY_CRITERIA, &self.criteria_path);
    }
}
