//! L'éditeur de l'onglet Combat : l'encaisseur, les listes de priorités et les séquences de
//! vague s'écrivent dans `TeamEntry::{tank, script, wave}`, avec les formateurs de `combat`.
//!
//! Chaque entrée du TOML est relue par le parseur à chaque frame (c'est peu coûteux) ; une
//! entrée illisible reste affichée telle quelle, en rouge, et ne disparaît que par son ✕.

use eframe::egui;
use swrayon::combat::{
    self, Condition, PlannedTurn, Priority, PriorityTarget, Target, enemy_labels,
};
use swrayon::config::{self, CriteriaFile, HpState, MonsterEntry, TeamEntry, WaveEntry};
use swrayon::dungeons::{Enemy, Floor};

use super::Sim;
use crate::App;
use crate::result::{ORANGE, RED};

/// Les skills actifs d'un membre : `(slot, "S3 Boar Hunt")`.
type MemberSkills = Vec<(u8, String)>;

/// Les attaques groupées d'un membre : `(slot, alliés possibles, combien au plus)`.
type MemberCoops = Vec<(u8, Vec<usize>, usize)>;

/// Ce que l'éditeur sait de l'équipe sans avoir besoin du run : refait seulement quand les
/// membres, le donjon, les monstres ou les caches changent (pas à chaque frame).
pub struct Setup {
    key: SetupKey,
    /// Les skills actifs de chaque membre ; les slots S1 à S4 sans nom si l'équipe ne se résout
    /// pas (le plan est refusé, mais l'éditeur doit rester utilisable).
    skills: Vec<MemberSkills>,
    /// Les attaques groupées de chaque membre (`combat::partners`), pour le menu ` with`.
    coops: Vec<MemberCoops>,
    /// Les ennemis de chaque vague du donjon de l'équipe.
    waves: Vec<Vec<Enemy>>,
    /// L'étage de l'équipe, pour vérifier les cibles des priorités comme `combat::plan`.
    floor: Option<Floor>,
    /// Les cibles ennemies possibles d'une liste de priorités : chaque nom de l'étage, et sa
    /// forme numérotée quand une vague a des homonymes.
    foes: Vec<PriorityTarget>,
}

#[derive(PartialEq)]
struct SetupKey {
    /// L'équipe sans ce que l'éditeur écrit (`tank`, `script`, `wave`).
    entry: TeamEntry,
    /// Les autres équipes et les monstres : une erreur de `resolve` peut venir d'eux.
    others: Vec<TeamEntry>,
    monsters: Vec<MonsterEntry>,
    /// Change quand un export ou un cache est rechargé.
    generation: u64,
}

impl SetupKey {
    fn of(team: usize, criteria: &CriteriaFile, generation: u64) -> Self {
        let mut entry = criteria.teams[team].clone();
        entry.tank = None;
        entry.script.clear();
        entry.wave.clear();
        let others = (0..criteria.teams.len())
            .filter(|&i| i != team)
            .map(|i| criteria.teams[i].clone())
            .collect();
        SetupKey {
            entry,
            others,
            monsters: criteria.monsters.clone(),
            generation,
        }
    }
}

impl Setup {
    /// Le `Setup` de l'équipe `team`, refait si sa clé a changé.
    pub fn refresh<'a>(
        slot: &'a mut Option<Setup>,
        app: &App,
        team: usize,
        generation: u64,
    ) -> &'a Setup {
        let entry = &app.criteria.teams[team];
        let key = SetupKey::of(team, &app.criteria, generation);
        if slot.as_ref().is_none_or(|s| s.key != key) {
            *slot = Some(Setup::build(app, entry, key));
        }
        slot.as_ref().expect("just built")
    }

    fn build(app: &App, entry: &TeamEntry, key: SetupKey) -> Setup {
        let floor = entry
            .dungeon
            .as_deref()
            .and_then(|d| app.dungeons.as_ref()?.floor(d))
            .cloned();
        let waves: Vec<Vec<Enemy>> = floor.as_ref().map_or_else(Vec::new, |f| f.waves.clone());
        let mut foes: Vec<PriorityTarget> = Vec::new();
        for w in &waves {
            for e in w {
                let same = |n: &str| n.eq_ignore_ascii_case(&e.name);
                if foes.iter().any(
                    |t| matches!(t, PriorityTarget::Enemy { name, number: None } if same(name)),
                ) {
                    continue;
                }
                foes.push(PriorityTarget::Enemy {
                    name: e.name.clone(),
                    number: None,
                });
            }
        }
        // Les formes numérotées, jusqu'au plus grand nombre d'homonymes d'une vague.
        let names: Vec<String> = foes.iter().map(|t| target_label(t, &[])).collect();
        let mut numbered = Vec::new();
        for name in names {
            let most = waves
                .iter()
                .map(|w| {
                    w.iter()
                        .filter(|e| e.name.eq_ignore_ascii_case(&name))
                        .count()
                })
                .max()
                .unwrap_or(0);
            if most > 1 {
                for n in 1..=most {
                    numbered.push(PriorityTarget::Enemy {
                        name: name.clone(),
                        number: Some(n),
                    });
                }
            }
        }
        foes.extend(numbered);
        let (skills, coops) = member_skills(app, entry);
        Setup {
            skills,
            coops,
            key,
            waves,
            floor,
            foes,
        }
    }

    pub fn wave_count(&self) -> usize {
        self.waves.len()
    }
}

/// Les skills actifs de chaque membre, depuis l'export et le cache ; à défaut, `S1` à `S4`
/// (et aucune attaque groupée).
fn member_skills(app: &App, entry: &TeamEntry) -> (Vec<MemberSkills>, Vec<MemberCoops>) {
    let generic = || {
        (1..=4)
            .map(|s| (s, format!("S{s}")))
            .collect::<MemberSkills>()
    };
    let mut out = vec![generic(); entry.members.len()];
    let mut coops = vec![MemberCoops::new(); entry.members.len()];
    let (Some(account), Some(bestiary), Some(skills)) = (&app.account, &app.bestiary, &app.skills)
    else {
        return (out, coops);
    };
    let Ok(resolved) = config::resolve(
        &app.criteria,
        account,
        bestiary,
        Some(skills),
        app.dungeons.as_ref(),
    ) else {
        return (out, coops);
    };
    let Some((ti, team)) = resolved
        .teams
        .iter()
        .enumerate()
        .find(|(_, t)| t.name == entry.name)
    else {
        return (out, coops);
    };
    let member = |id: &u64| {
        resolved
            .targets
            .iter()
            .find(|t| t.team == Some(ti) && t.monster.unit_id == *id)
    };
    let families: Vec<u32> = team
        .members
        .iter()
        .map(|id| member(id).map_or(0, |t| t.monster.master_id / 100))
        .collect();
    for (i, id) in team.members.iter().enumerate().take(out.len()) {
        let Some(t) = member(id) else {
            continue;
        };
        for skill in t
            .monster
            .skills
            .iter()
            .filter_map(|&(id, _)| skills.get(id))
        {
            if let Some((allies, max)) = combat::partners(skill, i, &families) {
                coops[i].push((skill.slot as u8, allies, max));
            }
        }
        let mut list: MemberSkills = t
            .monster
            .skills
            .iter()
            .filter_map(|&(id, _)| skills.get(id))
            .filter(|s| !combat::is_passive(s) && (1..=4).contains(&s.slot))
            .map(|s| (s.slot as u8, format!("S{} {}", s.slot, s.name)))
            .collect();
        list.sort_by_key(|(slot, _)| *slot);
        if !list.is_empty() {
            out[i] = list;
        }
    }
    (out, coops)
}

/// L'état de l'éditeur entre deux frames : une confirmation en attente et le dernier message.
#[derive(Default)]
pub struct EditorState {
    /// `(équipe, vague)` dont l'écrasement par « Fill in game order » attend une réponse.
    confirm: Option<(usize, usize)>,
    /// `(équipe, vague, message)` du dernier remplissage sans résultat.
    notice: Option<(usize, usize, String)>,
}

impl EditorState {
    /// Oublie l'état : l'export ou les caches ont changé.
    pub fn clear(&mut self) {
        *self = EditorState::default();
    }
}

// --- Briques communes ---------------------------------------------------------------------

/// Ce qu'un clic sur les boutons d'une ligne demande.
enum Move {
    Up,
    Down,
    Remove,
}

/// Les boutons ↑ ↓ ✕ d'une ligne.
fn row_buttons(ui: &mut egui::Ui, k: usize, len: usize) -> Option<Move> {
    let mut asked = None;
    ui.add_enabled_ui(k > 0, |ui| {
        if ui.small_button("↑").on_hover_text("Move up").clicked() {
            asked = Some(Move::Up);
        }
    });
    ui.add_enabled_ui(k + 1 < len, |ui| {
        if ui.small_button("↓").on_hover_text("Move down").clicked() {
            asked = Some(Move::Down);
        }
    });
    if ui.small_button("✕").on_hover_text("Remove").clicked() {
        asked = Some(Move::Remove);
    }
    asked
}

fn apply_move(list: &mut Vec<String>, k: usize, m: Move) {
    match m {
        Move::Up => list.swap(k, k - 1),
        Move::Down => list.swap(k, k + 1),
        Move::Remove => _ = list.remove(k),
    }
}

/// Une liste déroulante : renvoie l'indice de l'option cliquée. Les options ne sont construites
/// que si la liste est ouverte.
fn pick(
    ui: &mut egui::Ui,
    salt: &str,
    selected: &str,
    options: impl IntoIterator<Item = String>,
) -> Option<usize> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (i, o) in options.into_iter().enumerate() {
                if ui.selectable_label(o == selected, &o).clicked() {
                    chosen = Some(i);
                }
            }
        });
    chosen
}

/// Une entrée que le parseur refuse : le texte brut en rouge, l'erreur au survol.
fn unreadable(ui: &mut egui::Ui, text: &str, error: &str) {
    ui.colored_label(RED, text).on_hover_text(error);
    ui.colored_label(RED, error);
}

fn target_label(t: &PriorityTarget, members: &[String]) -> String {
    match t {
        PriorityTarget::Ally(i) => members.get(*i).cloned().unwrap_or_else(|| "?".into()),
        PriorityTarget::Enemy { name, number } => match number {
            Some(n) => format!("{name} {n}"),
            None => name.clone(),
        },
    }
}

fn skill_label(skills: &MemberSkills, slot: u8) -> String {
    skills
        .iter()
        .find(|(s, _)| *s == slot)
        .map_or_else(|| format!("S{slot}"), |(_, l)| l.clone())
}

// --- Team setup ---------------------------------------------------------------------------

/// « Team setup » : l'encaisseur et une liste de priorités par membre. Vrai si le TOML a changé.
pub fn team_setup(ui: &mut egui::Ui, entry: &mut TeamEntry, setup: &Setup) -> bool {
    let mut changed = false;
    egui::CollapsingHeader::new("Team setup")
        .id_salt(("combat_setup", &entry.name))
        .show(ui, |ui| {
            changed |= tank(ui, entry);
            let members = entry.members.clone();
            for (i, name) in members.iter().enumerate() {
                ui.separator();
                ui.strong(name);
                changed |= priorities(ui, entry, setup, i);
            }
            changed |= stray_scripts(ui, entry);
        });
    changed
}

fn tank(ui: &mut egui::Ui, entry: &mut TeamEntry) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Tank:");
        let shown = entry.tank.clone().unwrap_or_else(|| "none".into());
        let options = std::iter::once("none".to_string()).chain(entry.members.iter().cloned());
        if let Some(k) = pick(ui, "combat_tank", &shown, options) {
            entry.tank = (k > 0).then(|| entry.members[k - 1].clone());
            changed = true;
        }
        let known = entry.tank.as_ref().is_none_or(|t| {
            entry
                .members
                .iter()
                .any(|m| m.trim().eq_ignore_ascii_case(t.trim()))
        });
        if !known {
            ui.colored_label(RED, "not in the team");
        }
    });
    changed
}

/// La clé de `script` qui désigne le membre `name` (sans tenir compte de la casse).
fn script_key(entry: &TeamEntry, name: &str) -> Option<String> {
    entry
        .script
        .keys()
        .find(|k| k.trim().eq_ignore_ascii_case(name.trim()))
        .cloned()
}

fn priorities(ui: &mut egui::Ui, entry: &mut TeamEntry, setup: &Setup, i: usize) -> bool {
    let members = entry.members.clone();
    let name = members[i].clone();
    let skills = setup.skills.get(i).cloned().unwrap_or_default();
    let key = script_key(entry, &name);
    let mut list = key
        .as_ref()
        .and_then(|k| entry.script.get(k))
        .cloned()
        .unwrap_or_default();
    let before = list.clone();
    let mut asked = None;
    let len = list.len();
    for (k, text) in list.iter_mut().enumerate() {
        ui.push_id(("priority", i, k), |ui| {
            ui.horizontal(|ui| {
                match combat::parse_priority_entry(text, &members, setup.floor.as_ref()) {
                    Ok(p) => {
                        if let Some(p) = priority_row(ui, &p, &members, &skills, setup) {
                            *text = combat::format_priority(&p, &members);
                        }
                    }
                    Err(e) => unreadable(ui, text, &e),
                }
                if let Some(m) = row_buttons(ui, k, len) {
                    asked = Some((k, m));
                }
            });
        });
    }
    if let Some((k, m)) = asked {
        apply_move(&mut list, k, m);
    }
    if ui.small_button("+").on_hover_text("Add an entry").clicked() {
        let slot = skills.first().map_or(1, |(s, _)| *s);
        list.push(format!("S{slot}"));
    }
    if list == before {
        return false;
    }
    let key = key.unwrap_or(name);
    if list.is_empty() {
        entry.script.remove(&key);
    } else {
        entry.script.insert(key, list);
    }
    true
}

/// Une ligne de priorité : skill, cible, condition. `Some` si l'une a changé.
fn priority_row(
    ui: &mut egui::Ui,
    p: &Priority,
    members: &[String],
    skills: &MemberSkills,
    setup: &Setup,
) -> Option<Priority> {
    let mut new = p.clone();
    let mut changed = false;
    if let Some(k) = pick(
        ui,
        "slot",
        &skill_label(skills, p.slot),
        skills.iter().map(|(_, l)| l.clone()),
    ) {
        new.slot = skills[k].0;
        changed = true;
    }
    ui.label("→");
    let shown = p
        .target
        .as_ref()
        .map_or("none".to_string(), |t| target_label(t, members));
    let options = std::iter::once("none".to_string())
        .chain(members.iter().cloned())
        .chain(setup.foes.iter().map(|t| target_label(t, members)));
    if let Some(k) = pick(ui, "target", &shown, options) {
        new.target = match k {
            0 => None,
            k if k <= members.len() => Some(PriorityTarget::Ally(k - 1)),
            k => Some(setup.foes[k - 1 - members.len()].clone()),
        };
        changed = true;
    }
    ui.label("if");
    let cond = |c: Option<Condition>| match c {
        None => "none",
        Some(Condition::DefBreak) => "def_break",
        Some(Condition::NoDefBreak) => "!def_break",
    };
    let options = [None, Some(Condition::DefBreak), Some(Condition::NoDefBreak)];
    if let Some(k) = pick(
        ui,
        "condition",
        cond(p.condition),
        options.iter().map(|c| cond(*c).to_string()),
    ) {
        new.condition = options[k];
        changed = true;
    }
    changed.then_some(new)
}

/// Les listes de `script` qui ne sont celles d'aucun membre : elles refusent le plan, on les
/// montre pour pouvoir les retirer.
fn stray_scripts(ui: &mut egui::Ui, entry: &mut TeamEntry) -> bool {
    let strays: Vec<String> = entry
        .script
        .keys()
        .filter(|k| {
            !entry
                .members
                .iter()
                .any(|m| m.trim().eq_ignore_ascii_case(k.trim()))
        })
        .cloned()
        .collect();
    let mut changed = false;
    for k in strays {
        ui.horizontal(|ui| {
            ui.colored_label(RED, format!("script {k}: not in the team"));
            if ui
                .small_button("✕")
                .on_hover_text("Remove the list")
                .clicked()
            {
                entry.script.remove(&k);
                changed = true;
            }
        });
    }
    changed
}

// --- Séquence d'une vague -----------------------------------------------------------------

/// Ce qu'il faut pour « Fill in game order » : un run calculé et les skills.
pub struct Fill<'a> {
    pub sim: &'a Sim,
    pub skills: &'a swrayon::skills::Skills,
}

/// L'éditeur de séquence de la vague `wave` (à partir de 1). Vrai si le TOML a changé.
pub fn sequence(
    ui: &mut egui::Ui,
    entry: &mut TeamEntry,
    setup: &Setup,
    state: &mut EditorState,
    team: usize,
    wave: usize,
    fill: Option<&Fill>,
) -> bool {
    let Some(enemies) = wave.checked_sub(1).and_then(|i| setup.waves.get(i)) else {
        return false;
    };
    let Some(at) = entry.wave.iter().position(|w| w.wave == wave) else {
        return add_button(ui, entry, wave);
    };
    let members = entry.members.clone();
    let mut changed = false;
    let mut removed = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("Wave {wave} sequence"));
        changed |= ui
            .checkbox(&mut entry.wave[at].one_shot, "one_shot")
            .on_hover_text("The wave must fall in one turn")
            .changed();
        changed |= ui
            .checkbox(&mut entry.wave[at].before_enemies, "before_enemies")
            .on_hover_text(
                "The optimizer keeps the team's fastest member at least as fast as this wave's \
                 fastest enemy, so the team plays first",
            )
            .changed();
        changed |= fill_button(ui, entry, at, state, team, fill);
        if ui
            .small_button("+ turn")
            .on_hover_text("Add a turn")
            .clicked()
        {
            let labels = enemy_labels(enemies.iter().map(|e| e.name.as_str()));
            let target = labels.first().or(members.first());
            if let (Some(actor), Some(target)) = (members.first(), target) {
                entry.wave[at].turns.push(format!("{actor} -> {target}"));
                changed = true;
            }
        }
        if ui.small_button("Remove the sequence").clicked() {
            entry.wave.remove(at);
            removed = true;
        }
    });
    if removed {
        if state.confirm == Some((team, wave)) {
            state.confirm = None;
        }
        if state
            .notice
            .as_ref()
            .is_some_and(|n| (n.0, n.1) == (team, wave))
        {
            state.notice = None;
        }
        return true;
    }
    if state.confirm == Some((team, wave)) {
        changed |= confirm_row(ui, entry, at, state, team, fill);
    }
    if let Some((t, w, text)) = &state.notice
        && (*t, *w) == (team, wave)
    {
        ui.colored_label(ORANGE, text);
    }
    changed |= turn_rows(ui, entry, at, setup, wave, enemies);
    changed
}

/// Les `[[team.wave]]` que l'éditeur ne montre pas : une vague hors de l'étage, sans donjon, ou
/// déclarée deux fois. Elles refusent le plan : on les montre pour pouvoir les retirer.
pub fn stray_waves(ui: &mut egui::Ui, entry: &mut TeamEntry, setup: &Setup) -> bool {
    let count = setup.waves.len();
    let mut reasons = Vec::new();
    for (k, w) in entry.wave.iter().enumerate() {
        let reason = if setup.floor.is_none() {
            Some("the team has no known dungeon".to_string())
        } else if w.wave == 0 || w.wave > count {
            Some(format!("not a wave of the dungeon ({count} waves)"))
        } else if entry.wave[..k].iter().any(|p| p.wave == w.wave) {
            Some("declared twice".to_string())
        } else {
            None
        };
        if let Some(r) = reason {
            reasons.push((k, format!("wave {}: {r}", w.wave)));
        }
    }
    let mut removed = None;
    for (k, text) in &reasons {
        ui.horizontal(|ui| {
            ui.colored_label(RED, text);
            if ui
                .small_button("✕")
                .on_hover_text("Remove the entry")
                .clicked()
            {
                removed = Some(*k);
            }
        });
    }
    match removed {
        Some(k) => {
            entry.wave.remove(k);
            true
        }
        None => false,
    }
}

fn add_button(ui: &mut egui::Ui, entry: &mut TeamEntry, wave: usize) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.strong(format!("Wave {wave} sequence"));
        if ui.small_button("Add a sequence").clicked() {
            let at = entry
                .wave
                .iter()
                .position(|w| w.wave > wave)
                .unwrap_or(entry.wave.len());
            entry.wave.insert(
                at,
                WaveEntry {
                    wave,
                    one_shot: true,
                    before_enemies: false,
                    turns: Vec::new(),
                },
            );
            changed = true;
        }
    });
    changed
}

/// Le bouton « Fill in game order » : demande confirmation si la séquence n'est pas vide.
fn fill_button(
    ui: &mut egui::Ui,
    entry: &mut TeamEntry,
    at: usize,
    state: &mut EditorState,
    team: usize,
    fill: Option<&Fill>,
) -> bool {
    let wave = entry.wave[at].wave;
    let button = ui.add_enabled(
        fill.is_some(),
        egui::Button::new("Fill in game order").small(),
    );
    let button = if fill.is_none() {
        button.on_disabled_hover_text("Needs a computed run: fix the error shown above first")
    } else {
        button.on_hover_text("Replace the turns with the order the game plays them in")
    };
    if !button.clicked() {
        return false;
    }
    state.notice = None;
    if entry.wave[at].turns.is_empty() {
        return fill_now(entry, at, state, team, fill);
    }
    state.confirm = Some((team, wave));
    false
}

/// La question « écraser la séquence ? » sous les boutons.
fn confirm_row(
    ui: &mut egui::Ui,
    entry: &mut TeamEntry,
    at: usize,
    state: &mut EditorState,
    team: usize,
    fill: Option<&Fill>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.colored_label(ORANGE, "Replace the existing turns?");
        if ui.small_button("Replace").clicked() {
            changed = fill_now(entry, at, state, team, fill);
        }
        if ui.small_button("Cancel").clicked() {
            state.confirm = None;
        }
    });
    changed
}

/// Remplace les tours de `entry.wave[at]` par la suggestion du moteur.
fn fill_now(
    entry: &mut TeamEntry,
    at: usize,
    state: &mut EditorState,
    team: usize,
    fill: Option<&Fill>,
) -> bool {
    state.confirm = None;
    let wave = entry.wave[at].wave;
    let Some(fill) = fill else {
        return false;
    };
    let sim = fill.sim;
    let say = |state: &mut EditorState, text: &str| {
        state.notice = Some((team, wave, text.to_string()));
    };
    let plan = match combat::plan(entry, Some(&sim.floor), &entry.members) {
        Ok(p) => p,
        Err(e) => {
            say(state, &e);
            return false;
        }
    };
    let turns = combat::suggest_sequence(&plan, &sim.allies, &sim.floor, fill.skills, wave);
    if turns.is_empty() {
        let earlier_failed = sim
            .run
            .waves
            .iter()
            .any(|w| w.wave < wave && matches!(w.status, combat::WaveStatus::Failed(_)));
        say(
            state,
            if earlier_failed {
                "Nothing to suggest: fix the earlier waves first"
            } else {
                "No turn found for this wave"
            },
        );
        return false;
    }
    let enemies = wave
        .checked_sub(1)
        .and_then(|i| sim.floor.waves.get(i))
        .map_or(&[][..], Vec::as_slice);
    entry.wave[at].turns = turns
        .iter()
        .map(|t| combat::format_turn(t, &entry.members, enemies))
        .collect();
    true
}

fn turn_rows(
    ui: &mut egui::Ui,
    entry: &mut TeamEntry,
    at: usize,
    setup: &Setup,
    wave: usize,
    enemies: &[Enemy],
) -> bool {
    let members = entry.members.clone();
    let labels = enemy_labels(enemies.iter().map(|e| e.name.as_str()));
    let mut turns = entry.wave[at].turns.clone();
    let len = turns.len();
    let mut asked = None;
    for (k, text) in turns.iter_mut().enumerate() {
        ui.push_id(("turn", wave, k), |ui| {
            ui.horizontal(|ui| {
                match combat::parse_turn_entry(text, &members, enemies) {
                    Ok(t) => {
                        if let Some(t) = turn_row(ui, &t, &members, &labels, setup) {
                            *text = combat::format_turn(&t, &members, enemies);
                        }
                    }
                    Err(e) => unreadable(ui, text, &e),
                }
                if let Some(m) = row_buttons(ui, k, len) {
                    asked = Some((k, m));
                }
            });
        });
    }
    if let Some((k, m)) = asked {
        apply_move(&mut turns, k, m);
    }
    if turns == entry.wave[at].turns {
        return false;
    }
    entry.wave[at].turns = turns;
    true
}

/// Une ligne de tour : monstre, skill, cible. `Some` si l'un a changé.
fn turn_row(
    ui: &mut egui::Ui,
    t: &PlannedTurn,
    members: &[String],
    labels: &[String],
    setup: &Setup,
) -> Option<PlannedTurn> {
    let mut new = t.clone();
    let mut changed = false;
    let name = |i: usize| members.get(i).cloned().unwrap_or_else(|| "?".into());
    if let Some(k) = pick(ui, "actor", &name(t.actor), members.iter().cloned()) {
        new.actor = k;
        changed = true;
    }
    // Les alliés de ` with` dépendent du lanceur : retour au premier allié possible.
    if new.actor != t.actor {
        new.with = None;
    }
    let skills = setup.skills.get(new.actor).cloned().unwrap_or_default();
    // Le skill choisi n'existe pas forcément chez le nouveau monstre : retour à Auto.
    if new
        .slot
        .is_some_and(|s| !skills.iter().any(|(k, _)| *k == s))
        && new.actor != t.actor
    {
        new.slot = None;
    }
    let shown = new
        .slot
        .map_or("Auto".to_string(), |s| skill_label(&skills, s));
    let options = std::iter::once("Auto".to_string()).chain(skills.iter().map(|(_, l)| l.clone()));
    if let Some(k) = pick(ui, "slot", &shown, options) {
        new.slot = (k > 0).then(|| skills[k - 1].0);
        changed = true;
    }
    ui.label("→");
    let shown = match t.target {
        Target::Ally(i) => name(i),
        Target::Enemy(i) => labels.get(i).cloned().unwrap_or_else(|| "?".into()),
    };
    let options = members.iter().chain(labels).cloned();
    if let Some(k) = pick(ui, "target", &shown, options) {
        new.target = if k < members.len() {
            Target::Ally(k)
        } else {
            Target::Enemy(k - members.len())
        };
        changed = true;
    }
    changed |= with_menu(ui, &mut new, members, setup);
    // PV du lanceur : ceux de la simulation, pleins, ou à `low_hp` % (suffixe ` full`/` low`).
    let shown = match new.hp {
        None => "Simulated HP",
        Some(HpState::Full) => "Full HP",
        Some(HpState::Low) => "Low HP",
    };
    let options = ["Simulated HP", "Full HP", "Low HP"].map(String::from);
    if let Some(k) = pick(ui, "hp", shown, options) {
        new.hp = [None, Some(HpState::Full), Some(HpState::Low)][k];
        changed = true;
    }
    // Le skill ne doit pas tuer sa cible (suffixe ` no_kill`).
    changed |= ui
        .checkbox(&mut new.no_kill, "no kill")
        .on_hover_text("The wave fails if this skill kills its target")
        .changed();
    changed.then_some(new)
}

/// Les alliés de l'attaque groupée (suffixe ` with`), si le skill du tour en a une (Auto : l'un
/// des skills du lanceur). Aucune case cochée : le premier allié possible. Vrai si `t` a changé.
fn with_menu(ui: &mut egui::Ui, t: &mut PlannedTurn, members: &[String], setup: &Setup) -> bool {
    let coops = setup.coops.get(t.actor).map_or(&[][..], Vec::as_slice);
    let played = |(slot, _, _): &&(u8, Vec<usize>, usize)| t.slot.is_none_or(|s| s == *slot);
    // Les alliés possibles et le plus grand nombre, sur les skills que le tour peut jouer.
    let mut allies: Vec<usize> = Vec::new();
    let mut max = 0;
    for (_, a, m) in coops.iter().filter(played) {
        allies.extend(a);
        max = max.max(*m);
    }
    allies.sort_unstable();
    allies.dedup();
    if allies.is_empty() && t.with.is_none() {
        return false;
    }
    let name = |i: usize| members.get(i).map_or("?", String::as_str);
    let chosen = t.with.clone().unwrap_or_default();
    let shown = if chosen.is_empty() {
        "with: first possible".to_string()
    } else {
        let names: Vec<&str> = chosen.iter().map(|&i| name(i)).collect();
        format!("with: {}", names.join(", "))
    };
    let mut next = chosen.clone();
    ui.menu_button(shown, |ui| {
        ui.label(format!("Up to {max} allies attack together"));
        for &i in allies
            .iter()
            .chain(chosen.iter().filter(|i| !allies.contains(i)))
        {
            let mut on = next.contains(&i);
            let full = !on && next.len() >= max;
            let resp = ui.add_enabled(!full, egui::Checkbox::new(&mut on, name(i)));
            if resp.changed() {
                if on {
                    next.push(i);
                } else {
                    next.retain(|&k| k != i);
                }
            }
        }
    })
    .response
    .on_hover_text(
        "The allies that attack together with this skill. Pick the weakest to simulate the \
         worst case; none: the first possible ally in member order",
    );
    if next == chosen {
        return false;
    }
    t.with = (!next.is_empty()).then_some(next);
    true
}
