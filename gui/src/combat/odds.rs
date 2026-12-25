//! Les aléas du combat dans l'onglet Combat : l'arbre des scénarios calculé en arrière-plan, son
//! résumé, ce qui fait rater, les scénarios ratés ; un scénario cliqué se rejoue dans la frise.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use swrayon::combat::{self, Odds, Run};
use swrayon::skills::Skills;

use super::Sim;
use crate::result::{GREEN, GREY, ORANGE, RED};

/// Causes et scénarios ratés affichés, les plus lourds.
const SHOWN: usize = 20;

#[derive(Default)]
pub struct OddsPanel {
    /// Le calcul en cours et son départ.
    job: Option<(Receiver<Odds>, Instant)>,
    odds: Option<(Odds, Duration)>,
    /// Le scénario rejoué dans la frise : son rang dans `Odds::failed` et son déroulé.
    replay: Option<(usize, Run)>,
}

impl OddsPanel {
    /// Le déroulé à afficher dans la frise : le scénario choisi, sinon celui du dé fixe.
    pub fn shown_run<'a>(&'a self, sim: &'a Sim) -> &'a Run {
        self.replay.as_ref().map_or(&sim.run, |(_, run)| run)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, sim: &Sim, skills: &Skills) {
        self.poll(ui.ctx());
        ui.horizontal(|ui| {
            let running = self.job.is_some();
            let button = ui
                .add_enabled(!running, egui::Button::new("Random events"))
                .on_hover_text(
                    "Every way the fight can go: your debuffs resisted (ACC against RES, 15 % \
                     at least), co-op partners drawn at random, and your damage rolls (±2.8 % \
                     per hit). Gives the chance to clear the floor and the failed scenarios",
                );
            if button.clicked() {
                self.start(ui.ctx(), sim, skills);
            }
            if let Some((_, start)) = &self.job {
                ui.spinner();
                ui.label(format!("{:.0} s", start.elapsed().as_secs_f64()));
            } else if let Some((odds, took)) = &self.odds {
                summary(ui, odds, *took);
            }
        });
        let Some((odds, _)) = &self.odds else { return };
        if odds.failed.is_empty() {
            return;
        }
        if !odds.causes.is_empty() {
            egui::CollapsingHeader::new("What makes it fail")
                .id_salt(("odds_causes", sim.team))
                .default_open(true)
                .show(ui, |ui| {
                    for c in odds.causes.iter().take(SHOWN) {
                        ui.label(c.text());
                    }
                });
        }
        let mut clicked = None;
        egui::CollapsingHeader::new(format!(
            "Failed scenarios ({}), most likely first",
            odds.failed_count
        ))
        .id_salt(("odds_failed", sim.team))
        .show(ui, |ui| {
            ui.weak("Click one to replay it in the timeline below");
            for (i, s) in odds.failed.iter().take(SHOWN).enumerate() {
                let selected = self.replay.as_ref().is_some_and(|(k, _)| *k == i);
                if ui.selectable_label(selected, s.text()).clicked() {
                    clicked = Some(i);
                }
            }
        });
        if let Some(i) = clicked {
            self.replay = match &self.replay {
                Some((k, _)) if *k == i => None,
                _ => Some((
                    i,
                    combat::replay(
                        &sim.plan,
                        &sim.allies,
                        &sim.floor,
                        skills,
                        &odds.failed[i].path,
                    ),
                )),
            };
        }
        if let Some(i) = self.replay.as_ref().map(|(i, _)| *i) {
            let p = combat::percent(odds.failed[i].probability);
            ui.horizontal(|ui| {
                ui.colored_label(ORANGE, format!("Timeline: failed scenario {} ({p})", i + 1));
                if ui.button("Back to the main run").clicked() {
                    self.replay = None;
                }
            });
        }
    }

    fn start(&mut self, ctx: &egui::Context, sim: &Sim, skills: &Skills) {
        let (plan, allies, floor) = (sim.plan.clone(), sim.allies.clone(), sim.floor.clone());
        let skills = skills.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let odds = combat::odds(&plan, &allies, &floor, &skills, combat::SCENARIO_CAP);
            // Le panneau peut avoir été oublié (run recalculé) : rien à faire.
            let _ = tx.send(odds);
            ctx.request_repaint();
        });
        self.job = Some((rx, Instant::now()));
        self.odds = None;
        self.replay = None;
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some((rx, start)) = &self.job else { return };
        match rx.try_recv() {
            Ok(odds) => {
                self.odds = Some((odds, start.elapsed()));
                self.job = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
            Err(TryRecvError::Disconnected) => self.job = None,
        }
    }
}

/// « Floor cleared 90 % (wave 2: 99.36 %, …) », en vert à 99 % et plus, orange à 90 %, rouge
/// en dessous.
fn summary(ui: &mut egui::Ui, odds: &Odds, took: Duration) {
    if odds.scenarios <= 1 && odds.failed.is_empty() && odds.success >= 1.0 {
        ui.colored_label(GREY, "No random event, and no damage roll can fail");
        return;
    }
    let color = if odds.success >= 0.99 {
        GREEN
    } else if odds.success >= 0.9 {
        ORANGE
    } else {
        RED
    };
    ui.label(RichText::new(odds.summary()).color(color).strong());
    ui.weak(format!(
        "{} scenarios, {:.1} s",
        odds.scenarios,
        took.as_secs_f64()
    ));
}
