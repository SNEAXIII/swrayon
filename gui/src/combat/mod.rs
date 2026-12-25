//! L'onglet Combat : le déroulé du donjon d'une équipe, vague par vague (`swrayon::combat`).

mod editor;
mod odds;
mod timeline;

use eframe::egui::{self, RichText};
use std::time::Duration;
use swrayon::combat::{self, Fighter, Run, WaveStatus};
use swrayon::config::{self, CriteriaFile};
use swrayon::dungeons::Floor;

use crate::App;
use crate::result::{GREEN, GREY, RED};

/// Ce que le run a lu : il est recalculé quand un de ces éléments change, pas à chaque frame.
#[derive(PartialEq)]
struct Key {
    criteria: CriteriaFile,
    team: usize,
    use_build: bool,
    /// Un nouveau calcul change `elapsed` ; ouvrir ou changer de fichier vide le rapport.
    report: (bool, Duration),
}

/// Un run calculé, avec ce qu'il faut pour l'afficher.
pub struct Sim {
    pub team: usize,
    /// `master_id` des icônes, résolus une fois au calcul : alliés, puis ennemis par vague.
    pub ally_icons: Vec<Option<u32>>,
    pub enemy_icons: Vec<Vec<Option<u32>>>,
    pub allies: Vec<Fighter>,
    pub floor: Floor,
    /// Le plan joué, pour rejouer un scénario des aléas.
    pub plan: combat::CombatPlan,
    pub run: Run,
}

#[derive(Default)]
pub struct CombatTab {
    team: usize,
    use_build: bool,
    cache: Option<(Key, Result<Sim, String>)>,
    /// Ce que l'éditeur lit de l'équipe sans le run (skills des membres, ennemis des vagues).
    setup: Option<editor::Setup>,
    /// Change quand l'export ou un cache est rechargé : refait `setup`.
    generation: u64,
    edit: editor::EditorState,
    /// Les aléas du run affiché ; oubliés quand le run est recalculé.
    odds: odds::OddsPanel,
}

impl CombatTab {
    /// Oublie le run : l'export ou les caches ont changé.
    pub fn invalidate(&mut self) {
        self.cache = None;
        self.generation += 1;
        self.edit.clear();
    }
}

pub fn ui(ui: &mut egui::Ui, app: &mut App) {
    // Le cache est sorti de `app` le temps de l'affichage, qui lit `app` sans le modifier.
    let mut tab = std::mem::take(&mut app.combat);
    show(ui, app, &mut tab);
    app.combat = tab;
}

fn show(ui: &mut egui::Ui, app: &mut App, tab: &mut CombatTab) {
    let teams = &app.criteria.teams;
    if teams.is_empty() {
        ui.label("Add a team in the Teams tab");
        return;
    }
    tab.team = tab.team.min(teams.len() - 1);
    // Un membre sans build : pas de combat avec le build optimisé (les runes en place restent
    // simulables).
    let blocked = app.report.as_ref().is_some_and(|r| {
        r.missing_builds(Some(&teams[tab.team].name))
            .next()
            .is_some()
    });
    if app.report.is_none() || blocked {
        tab.use_build = false;
    }
    ui.horizontal(|ui| {
        ui.label("Team:");
        egui::ComboBox::from_id_salt("combat_team")
            .selected_text(&teams[tab.team].name)
            .show_ui(ui, |ui| {
                for (i, t) in teams.iter().enumerate() {
                    ui.selectable_value(&mut tab.team, i, &t.name);
                }
            });
        ui.add_enabled_ui(app.report.is_some(), |ui| {
            ui.selectable_value(&mut tab.use_build, false, "Current runes");
            ui.add_enabled_ui(!blocked, |ui| {
                let reason = if blocked {
                    "A member has no build: the optimized build cannot be simulated"
                } else {
                    "Run a computation first"
                };
                ui.selectable_value(&mut tab.use_build, true, "Optimized build")
                    .on_disabled_hover_text(reason);
            });
        });
    });
    if let Some(r) = &app.report {
        crate::result::no_build_banner(
            ui,
            r,
            Some(&teams[tab.team].name),
            "the optimized build cannot be simulated, only the current runes",
        );
    }
    let key = Key {
        criteria: app.criteria.clone(),
        team: tab.team,
        use_build: tab.use_build,
        report: (app.report.is_some(), app.elapsed),
    };
    if tab.cache.as_ref().is_none_or(|(k, _)| *k != key) {
        let result = simulate(app, tab.team, tab.use_build);
        tab.cache = Some((key, result));
        tab.odds = odds::OddsPanel::default();
    }
    let Some((_, result)) = &tab.cache else {
        return;
    };
    let team = tab.team;
    let setup = editor::Setup::refresh(&mut tab.setup, app, team, tab.generation);
    let mut changed = false;
    egui::ScrollArea::both().show(ui, |ui| {
        changed |= editor::team_setup(ui, &mut app.criteria.teams[team], setup);
        match result {
            Err(e) => _ = ui.colored_label(RED, e),
            Ok(sim) => {
                verdict(ui, &sim.run);
                if let Some(skills) = &app.skills {
                    tab.odds.ui(ui, sim, skills);
                }
            }
        }
        ui.separator();
        changed |= editor::stray_waves(ui, &mut app.criteria.teams[team], setup);
        for n in 1..=setup.wave_count() {
            let fill = match (result, &app.skills) {
                (Ok(sim), Some(skills)) => Some(editor::Fill { sim, skills }),
                _ => None,
            };
            changed |= editor::sequence(
                ui,
                &mut app.criteria.teams[team],
                setup,
                &mut tab.edit,
                team,
                n,
                fill.as_ref(),
            );
            if let Ok(sim) = result
                && let Some(w) = tab.odds.shown_run(sim).waves.iter().find(|w| w.wave == n)
            {
                timeline::wave(ui, app, sim, w);
            }
            ui.add_space(6.0);
        }
    });
    if changed {
        // Le run se recalcule à la frame suivante (la clé contient les critères).
        ui.ctx().request_repaint();
    }
}

/// Le verdict global : la vague ratée, ou toutes réussies, ou des vagues sans séquence.
fn verdict(ui: &mut egui::Ui, run: &Run) {
    let failed = run.waves.iter().find_map(|w| match &w.status {
        WaveStatus::Failed(f) => Some((w.wave, f)),
        _ => None,
    });
    let text = if let Some((wave, f)) = failed {
        RichText::new(format!("Failed at wave {wave}: {f}")).color(RED)
    } else if run.waves.iter().all(|w| w.status == WaveStatus::Cleared) {
        RichText::new("Every wave cleared").color(GREEN)
    } else {
        RichText::new("Some waves are not computed (no sequence)").color(GREY)
    };
    ui.label(text.strong());
}

/// Le combat de l'équipe `team` des critères ; une erreur est un message pour l'utilisateur.
fn simulate(app: &App, team: usize, use_build: bool) -> Result<Sim, String> {
    let account = app.account.as_ref().ok_or("Choose an export first")?;
    let (Some(bestiary), Some(skills)) = (&app.bestiary, &app.skills) else {
        return Err("No bestiary or skills cache: run Update the bestiary".into());
    };
    if !skills.has_effects() {
        return Err("The skills cache has no effects: run Update the bestiary".into());
    }
    let dungeons = app.dungeons.as_ref().ok_or("No dungeons cache")?;
    let entry = &app.criteria.teams[team];
    let name = &entry.name;
    let dungeon = entry
        .dungeon
        .as_deref()
        .ok_or_else(|| format!("Team {name} has no dungeon: choose one in the Teams tab"))?;
    let floor = dungeons
        .floor(dungeon)
        .ok_or_else(|| format!("Unknown dungeon: {dungeon}"))?;
    let report = match (use_build, &app.report) {
        (true, None) => return Err("Run a computation to use the optimized build".into()),
        (true, Some(r)) => Some(r),
        (false, _) => None,
    };
    let resolved = config::resolve(
        &app.criteria,
        account,
        bestiary,
        Some(skills),
        Some(dungeons),
    )?;
    let plan = combat::plan(entry, Some(floor), &entry.members)?;
    let allies = combat::fighters(&resolved, entry, account, bestiary, skills, report)?;
    let run = combat::simulate(&plan, &allies, floor, skills);
    let icon = |name: &str| bestiary.find(name.trim()).first().copied();
    Ok(Sim {
        team,
        ally_icons: allies.iter().map(|a| icon(&a.name)).collect(),
        enemy_icons: floor
            .waves
            .iter()
            .map(|w| w.iter().map(|e| icon(&e.name)).collect())
            .collect(),
        allies,
        floor: floor.clone(),
        plan,
        run,
    })
}
