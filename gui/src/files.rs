//! Chargement et écriture : export, critères, préférences eframe.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use swrayon::bestiary::Bestiary;
use swrayon::config::{self, CriteriaFile};
use swrayon::dungeons::Dungeons;
use swrayon::export;
use swrayon::skills::Skills;

use crate::{App, BESTIARY, KEY_CRITERIA, KEY_EXPORT, SKILLS, Tab};

impl App {
    pub(crate) fn new(storage: Option<&dyn eframe::Storage>) -> Self {
        let get = |key| storage.and_then(|s| eframe::get_value::<Option<PathBuf>>(s, key)?);
        let mut app = App {
            criteria: CriteriaFile::default(),
            criteria_path: None,
            export_path: None,
            account: None,
            bestiary: None,
            skills: Skills::load(SKILLS).ok(),
            dungeons: Some(Dungeons::bundled()),
            report: None,
            result_path: PathBuf::new(),
            elapsed: Duration::ZERO,
            error: None,
            warnings: Vec::new(),
            tab: Tab::Monsters,
            job: None,
            started: Instant::now(),
            exclusion_filter: String::new(),
            monster_filter: String::new(),
            new_focus: None,
            selected: None,
            runes: Default::default(),
            combat: Default::default(),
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

    pub(crate) fn set_export(&mut self, path: PathBuf) {
        match export::load(&path) {
            Ok(a) => {
                self.account = Some(a);
                self.runes.invalidate();
                self.combat.invalidate();
            }
            Err(e) => {
                self.account = None;
                self.combat.invalidate();
                self.error = Some(e);
            }
        }
        self.export_path = Some(path);
        // Le rapport portait sur l'ancien export.
        self.report = None;
    }

    pub(crate) fn open(&mut self, path: PathBuf) {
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

    pub(crate) fn new_criteria(&mut self) {
        self.criteria = CriteriaFile::default();
        self.criteria_path = None;
        self.report = None;
        self.selected = None;
    }

    /// Renumérote les priorités de 1 à N dans l'ordre de la liste, puis écrit le TOML. Sans
    /// chemin, demande où écrire. `false` si rien n'a été écrit.
    pub(crate) fn save(&mut self, ask: bool) -> bool {
        let path = match (&self.criteria_path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let dialog = rfd::FileDialog::new()
                    .add_filter("TOML", &["toml"])
                    .set_file_name("criteria.toml");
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
}
