//! Les travaux en arrière-plan : le calcul et la mise à jour du bestiaire.

use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui;
use swrayon::Computed;
use swrayon::bestiary::Bestiary;
use swrayon::skills::Skills;

use crate::{App, BESTIARY, Tab};

/// Ce qu'un thread de travail renvoie.
pub enum Outcome {
    /// Le calcul et son temps.
    Computed(Result<(Computed, Duration), String>),
    Bestiary(Result<(Bestiary, Skills), String>),
}

impl App {
    pub(crate) fn compute(&mut self, ctx: &egui::Context) {
        let Some(export_path) = self.export_path.clone() else {
            self.error = Some("Choose an export first".into());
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
                swrayon::compute(criteria_path, export_path, BESTIARY, false, None)
                    .map(|done| (done, start.elapsed())),
            )
        });
    }

    pub(crate) fn update_bestiary(&mut self, ctx: &egui::Context) {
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
        self.started = Instant::now();
    }

    pub(crate) fn poll(&mut self) {
        let Some(rx) = &self.job else { return };
        let outcome = match rx.try_recv() {
            Ok(o) => o,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                self.error = Some("The task stopped without a result".into());
                return;
            }
        };
        self.job = None;
        match outcome {
            Outcome::Computed(Ok((done, elapsed))) => {
                self.report = Some(done.report);
                self.warnings = done.warnings;
                self.result_path = done.path;
                self.elapsed = elapsed;
                self.tab = Tab::Result;
            }
            Outcome::Bestiary(Ok((b, s))) => {
                self.bestiary = Some(b);
                self.skills = Some(s);
                self.combat.invalidate();
            }
            Outcome::Computed(Err(e)) | Outcome::Bestiary(Err(e)) => self.error = Some(e),
        }
    }
}
