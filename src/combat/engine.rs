//! Moteur de tours du combat : la boucle de ticks de `turns.rs` (7 × vitesse par tick, barre
//! pleine à `FULL`, égalité au plus à gauche, alliés avant ennemis, barre remise à 0 après le
//! tour, surplus perdu), vague par vague, avec cooldowns et séquences.
//!
//! Les skills alliés font leurs dégâts (`damage.rs`), posent leurs effets (`effects.rs`) et
//! déclenchent leurs passifs (`passives.rs`). Dans une vague `one_shot = false`, les ennemis
//! jouent aussi et tapent (`Battle::enemy_turn`) ; un allié à 0 PV arrête le run.

use std::fmt;

use super::coop::{self, CoopLog};
use super::damage::{Attack, Shot};
use super::effects::{ActiveEffect, AtbChange, EffectKind, Held};
use super::odds::Dice;
use super::passives::{self, PassiveLog};
use super::plan::{CombatPlan, Condition, PlannedTurn, Priority, PriorityTarget, Target, WavePlan};
use super::{ATK_UP, DEF_BREAK, ENEMY_BASE_CD, IGNORE_DEF, MARK};
use crate::config::{self, HpState};
use crate::dungeons::{Enemy, Floor};
use crate::gear::{DmgMods, RelicBonus};
use crate::skills::{Skill, Skills, Var};

/// Barre pleine, comme dans `turns.rs`, en centièmes de pourcent.
const FULL: u64 = 10_000;
/// Garde-fou par vague : un allié à vitesse nulle ou mort ne jouerait jamais.
const MAX_TICKS: u32 = 2_000;

/// Ce que l'équipement d'un allié change au combat : effets des artefacts et bonus de la relique
/// (Conquest dans les dégâts infligés, Resolute dans les dégâts reçus).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FighterGear {
    pub mods: DmgMods,
    pub relic: RelicBonus,
}

/// Les dégâts en plus d'un skill allié, en % (additionnés entre eux et avec *Female Warrior*).
// ponytail: ces « Increase Damage » s'additionnent et multiplient les dégâts finaux ; aucune
// source ne dit s'ils entrent dans le terme additif des dégâts infligés.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Boost {
    /// Sur tous les coups (Talia S3 pour l'allié qui attaque avec elle).
    pub(super) pct: f64,
    /// Sur les coups contre une cible à 50 % de PV ou moins (Talia S3).
    pub(super) low_hp_pct: f64,
}

/// Un combattant, allié ou ennemi, avec ses stats de combat.
#[derive(Debug, Clone, Default)]
pub struct Fighter {
    pub name: String,
    /// Position à gauche (0) dans l'équipe, ou dans la vague pour un ennemi.
    pub position: usize,
    /// « Fire », « Water », « Wind », « Light », « Dark » ; vide si inconnu.
    pub element: String,
    pub max_hp: u32,
    pub hp: u32,
    pub atk: u32,
    pub def: u32,
    /// Vitesse de combat.
    pub speed: u32,
    /// Taux de critique en % (lead compris).
    pub crit_rate: f64,
    /// Dégâts critiques en % (tours compris).
    pub crit_dmg: f64,
    /// Précision de fiche en %, sans les passifs de l'équipe (le moteur ajoute
    /// `config::precision_accuracy` au début du combat). 0 pour un ennemi.
    pub accuracy: f64,
    /// Résistance en % : la fiche d'un allié, la RES SWARFARM d'un ennemi.
    pub resistance: f64,
    /// Les skills et leur niveau dans l'export. Un allié les joue tous **au niveau max** (dégâts
    /// et cooldown) ; `skills_not_max` liste ceux qui n'y sont pas. Un ennemi garde son niveau.
    pub skills: Vec<(Skill, u8)>,
    /// L'équipement du build ; vide pour un ennemi.
    pub gear: FighterGear,
    /// `master_id` du monstre (0 pour un ennemi ou inconnu) : sa famille est `master_id / 100`
    /// (attaques groupées, `coop.rs`).
    pub master_id: u32,
}

impl Fighter {
    /// Les skills dont le niveau est sous le max, joués au max quand même (allié) : (slot, niveau,
    /// niveau max). Les skills sans slot (SWARFARM donne -1 à quelques-uns) sont ignorés.
    pub fn skills_not_max(&self) -> Vec<(u8, u8, u8)> {
        self.skills
            .iter()
            .filter_map(|(s, level)| {
                Some((
                    u8::try_from(s.slot).ok().filter(|&n| n > 0)?,
                    *level,
                    s.max_level(),
                ))
            })
            .filter(|&(_, level, max)| level < max)
            .collect()
    }

    /// Un ennemi de l'étage : ses skills viennent du cache `skills` (un id absent est ignoré),
    /// au niveau 1 (SWARFARM ne donne pas les niveaux de skill des monstres de donjon) ; il
    /// critique toujours (CR 100), avec CD = [`ENEMY_BASE_CD`] + son bonus.
    pub fn from_enemy(enemy: &Enemy, position: usize, skills: &Skills) -> Self {
        Fighter {
            name: enemy.name.clone(),
            position,
            element: enemy.element.clone(),
            max_hp: enemy.hp,
            hp: enemy.hp,
            atk: enemy.atk,
            def: enemy.def,
            speed: enemy.spd,
            crit_rate: 100.0,
            crit_dmg: ENEMY_BASE_CD + f64::from(enemy.crit_bonus),
            accuracy: 0.0,
            resistance: f64::from(enemy.res),
            skills: enemy
                .skills
                .iter()
                .filter_map(|&id| skills.get(id))
                .map(|s| (s.clone(), 1))
                .collect(),
            gear: FighterGear::default(),
            master_id: 0,
        }
    }

    /// Le skill actif du slot 1 à 4.
    pub fn skill(&self, slot: u8) -> Option<&Skill> {
        self.skills
            .iter()
            .map(|(s, _)| s)
            .find(|s| !passives::is_passive(s) && i16::from(s.slot) == i16::from(slot))
    }
}

/// Un skill sur une cible : un seul `HitLog` par cible et par tour, avec le détail par coup.
#[derive(Debug, Clone, PartialEq)]
pub struct HitLog {
    pub target: Target,
    pub target_name: String,
    pub damage: u32,
    /// Les dégâts de chaque coup portés, dans l'ordre (leur somme est `damage`) ; moins que les
    /// coups du skill si la cible meurt entre deux.
    pub hits: Vec<u32>,
    pub crit: bool,
    /// CR atteint contre cette cible, élément compris.
    pub crit_rate: f64,
    /// Coup écrasé (désavantage d'élément, −30 %).
    pub glancing: bool,
    /// PV de la cible après le coup.
    pub hp_left: u32,
    /// Pas de crit : le CR atteint est sous 100.
    pub alert: Option<String>,
}

/// Un tour joué.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnLog {
    pub tick: u32,
    /// Qui joue : un allié (indice dans l'équipe) ou un ennemi (indice dans la vague).
    pub actor: Target,
    pub actor_name: String,
    /// Slot et nom du skill ; `None` pour un tour d'ennemi qui n'attaque pas.
    pub slot: Option<u8>,
    pub skill: Option<String>,
    pub target: Option<Target>,
    pub hits: Vec<HitLog>,
    /// Les coups du passif déclenché après l'attaque, s'il y en a un.
    pub passive: Option<PassiveLog>,
    /// Les alliés qui ont attaqué avec le lanceur (`coop.rs`), dans l'ordre.
    pub together: Vec<CoopLog>,
    /// Les effets durables posés pendant ce tour (durée au moment de la pose).
    pub applied: Vec<ActiveEffect>,
    /// Les changements de barre d'attaque donnés pendant ce tour (appliqués au tick suivant).
    pub atb: Vec<AtbChange>,
    /// Les effets actifs après le tour (fin de tour comprise), alliés puis ennemis.
    pub active: Vec<ActiveEffect>,
    /// Effets non gérés ou conditions inconnues rencontrés pendant ce tour.
    pub warnings: Vec<String>,
    /// PV de tous les alliés, puis de tous les ennemis, après le tour.
    pub allies_hp: Vec<u32>,
    pub enemies_hp: Vec<u32>,
}

/// Pourquoi une vague est ratée.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// Le monstre qui joue n'est pas celui que la séquence attend.
    OrderMismatch { expected: String, actual: String },
    /// Un ennemi joue avant la mort de l'objectif, dans une vague `one_shot`.
    Cut { tick: u32, enemy: String },
    /// La séquence est finie et l'objectif vit : (nom, PV restants) de chaque ennemi de l'objectif.
    Missing { remaining: Vec<(String, u32)> },
    /// Le monstre n'a pas ce skill.
    NoSkill { actor: String, slot: u8 },
    /// Le skill est en cooldown ; `ready_turn` : le numéro du tour où il revient.
    OnCooldown {
        actor: String,
        slot: u8,
        ready_turn: u32,
    },
    /// Pas de séquence de slot imposé, et aucune entrée de la liste de priorités ne s'applique.
    NoPriority { actor: String },
    /// Plan incohérent avec l'étage ou l'équipe (cible, indice, nom ambigu).
    Invalid(String),
    /// Plus personne ne joue (vitesse nulle, alliés morts).
    Stalled,
    /// Un allié tombe à 0 PV sous les coups des ennemis (vague `one_shot = false`).
    AllyDied { ally: String },
    /// Un tour ` no_kill` a tué sa cible (ou, en AoE, un ennemi de la vague).
    Overkill { actor: String, target: String },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::OrderMismatch { expected, actual } => {
                write!(f, "expected {expected}, {actual} plays")
            }
            Failure::Cut { tick, enemy } => write!(f, "tick {tick}: {enemy} plays before the kill"),
            Failure::Missing { remaining } => {
                let left: Vec<String> = remaining
                    .iter()
                    .map(|(n, hp)| format!("{n} {hp} HP"))
                    .collect();
                write!(f, "sequence over, still alive: {}", left.join(", "))
            }
            Failure::NoSkill { actor, slot } => write!(f, "{actor} has no skill S{slot}"),
            Failure::OnCooldown {
                actor,
                slot,
                ready_turn,
            } => write!(
                f,
                "{actor}'s S{slot} is on cooldown until its turn {ready_turn}"
            ),
            Failure::NoPriority { actor } => write!(f, "no priority applies for {actor}"),
            Failure::Invalid(message) => f.write_str(message),
            Failure::Stalled => f.write_str("nobody can play"),
            Failure::AllyDied { ally } => write!(f, "{ally} died"),
            Failure::Overkill { actor, target } => {
                write!(f, "{actor} killed {target} too early")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum WaveStatus {
    /// L'objectif est mort.
    Cleared,
    Failed(Failure),
    /// Pas de séquence : la vague n'est pas simulée.
    NotComputed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WaveRun {
    /// Numéro de la vague, à partir de 1.
    pub wave: usize,
    pub status: WaveStatus,
    pub turns: Vec<TurnLog>,
    pub warnings: Vec<String>,
    /// La marge de chaque ennemi de l'objectif, pour la variance des coups alliés (`odds.rs`) ;
    /// vide pour une vague non calculée.
    pub margins: Vec<Margin>,
}

/// Ce qui sépare un ennemi de l'objectif de l'autre verdict, en dégâts : les coups alliés sont
/// joués à la variance moyenne, et la variance de chaque coup s'ajoute à `sigma`.
#[derive(Debug, Clone, PartialEq)]
pub struct Margin {
    pub enemy: String,
    /// Mort : les dégâts du coup qui l'a tué au-delà de ses PV ; vivant : − ses PV restants.
    pub margin: f64,
    /// Écart type des dégâts alliés qu'il a reçus (jusqu'au coup qui l'a tué).
    pub sigma: f64,
}

/// Le déroulé d'un étage, arrêté à la première vague ratée.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Run {
    pub waves: Vec<WaveRun>,
}

impl Run {
    /// La première (et dernière) vague ratée.
    pub fn failure(&self) -> Option<&Failure> {
        self.waves.iter().find_map(|w| match &w.status {
            WaveStatus::Failed(f) => Some(f),
            _ => None,
        })
    }
}

/// L'état d'un combattant pendant le combat.
pub(super) struct Unit {
    pub(super) f: Fighter,
    bar: u64,
    /// Barre d'attaque à ajouter au prochain tick, en centièmes de pourcent .
    pub(super) atb: u64,
    /// Tours déjà joués, de toutes les vagues.
    pub(super) turns: u32,
    /// Par slot (indice 1 à 4) : le numéro de tour à partir duquel le skill est prêt ; l'indice 0
    /// sert au passif.
    pub(super) ready: [u32; 5],
    /// Buffs et debuffs durables posés sur lui.
    pub(super) effects: Vec<Held>,
    /// Somme des variances (écart type²) des dégâts alliés reçus dans la vague.
    spread2: f64,
    /// Le coup qui l'a tué : (dégâts au-delà de ses PV, `spread2` à ce coup).
    kill: Option<(f64, f64)>,
}

impl Unit {
    fn new(f: Fighter) -> Self {
        Unit {
            f,
            bar: 0,
            atb: 0,
            turns: 0,
            ready: [0; 5],
            effects: Vec::new(),
            spread2: 0.0,
            kill: None,
        }
    }

    pub(super) fn alive(&self) -> bool {
        self.f.hp > 0
    }

    fn has(&self, kind: EffectKind) -> bool {
        self.effects.iter().any(|e| e.kind == kind)
    }

    /// Porte un effet bénéfique (ATK↑).
    pub(super) fn has_buff(&self) -> bool {
        self.effects.iter().any(|e| !e.kind.harmful())
    }

    /// DEF de combat : la fiche, moins DEF↓ s'il est posé.
    fn defense(&self) -> f64 {
        let def = f64::from(self.f.def);
        if self.has(EffectKind::DefBreak) {
            def * (1.0 - DEF_BREAK)
        } else {
            def
        }
    }

    /// Le combattant tel qu'il frappe : ATK↑ compris. Sans ses skills, inutiles pour le calcul.
    fn striker(&self) -> Fighter {
        let atk = if self.has(EffectKind::AtkUp) {
            f64::from(self.f.atk) * (1.0 + self.f.gear.mods.atk_buff_value(ATK_UP))
        } else {
            f64::from(self.f.atk)
        };
        Fighter {
            atk: atk.floor() as u32,
            ..self.f.clone()
        }
    }

    /// DEF↓ posé sur lui.
    fn has_def_break(&self) -> bool {
        self.has(EffectKind::DefBreak)
    }
}

/// Un ennemi de la vague par son nom (`foes` : les noms de la vague ; `number` : rang parmi les
/// homonymes, à partir de 1). `Ok(None)` : la vague n'a pas cet ennemi (la priorité ne s'applique pas ici) ; `Err` : le nom
/// est ambigu sans numéro.
pub fn resolve_enemy<'a>(
    foes: impl IntoIterator<Item = &'a str>,
    name: &str,
    number: Option<usize>,
) -> Result<Option<usize>, String> {
    let homonyms: Vec<usize> = foes
        .into_iter()
        .enumerate()
        .filter(|(_, e)| e.trim().eq_ignore_ascii_case(name.trim()))
        .map(|(i, _)| i)
        .collect();
    match (number, homonyms.len()) {
        (_, 0) => Ok(None),
        (None, 1) => Ok(Some(homonyms[0])),
        (None, _) => Err(format!("target \"{name}\" is ambiguous in this wave")),
        (Some(n), _) => Ok(n.checked_sub(1).and_then(|k| homonyms.get(k).copied())),
    }
}

/// Déroule `plan` sur `floor` avec l'équipe `allies` (dans l'ordre des membres du plan).
///
/// `skills` : le cache des skills (`data/skills.json`), pour les skills des ennemis de l'étage ;
/// les skills des alliés sont déjà dans les [`Fighter`]. Les PV et les cooldowns passent d'une
/// vague à l'autre ; les barres repartent de 0.
pub fn simulate(plan: &CombatPlan, allies: &[Fighter], floor: &Floor, skills: &Skills) -> Run {
    run_waves(plan, allies, floor, skills, None, false, &mut Dice::fixed()).0
}

/// Une borne haute de [`simulate`] pour le solveur, avec des combattants au moins aussi forts
/// que les vrais. Dans une vague `one_shot` à séquence, les tours alliés se jouent dans l'ordre
/// de la séquence, sans ticks ni tours ennemis (un autre ordre réel, ou un cut, échoue de toute
/// façon). La CD 222 et la 223 comptent en entier (la cible meurt plus tôt ici : ses PV % ne
/// bornent rien). Un tour ` no_kill` ne fait jamais tomber ses cibles sous 1 PV : un vrai
/// build qui passe ne les tue pas non plus.
///
/// `None` si le déroulé ne borne pas le vrai :
/// - un skill à cible unique vise un ennemi déjà mort (le vrai, plus faible, l'aurait touché,
///   et son passif se serait déclenché) ;
/// - un allié a un passif remis à zéro par un kill (Tempest) et un ennemi meurt au tour d'un
///   autre membre (en vrai, ce kill pourrait tomber au tour du porteur, et lui rendre son
///   passif) ;
/// - une condition de priorité (`if def_break`) est lue sur un ennemi déjà mort : en vrai, vivant,
///   il aurait pu porter un autre état et faire choisir un autre skill ;
/// - un skill (ou un passif) joué lit les PV actuels de la cible (`TargetCurHp`,
///   `TargetCurHpRate`) : ils sont plus bas ici qu'en vrai.
///
/// Le déroulé s'arrête après la première vague calculée : la suivante ne serait pas bornée (une
/// vague nettoyée plus vite laisse d'autres cooldowns).
pub fn simulate_bound(
    plan: &CombatPlan,
    allies: &[Fighter],
    floor: &Floor,
    skills: &Skills,
) -> Option<Run> {
    let (run, _, void) = run_waves(plan, allies, floor, skills, None, true, &mut Dice::fixed());
    (!void).then_some(run)
}

/// La formule du skill lit-elle les PV actuels de la cible ?
fn reads_target_hp(skill: &Skill) -> bool {
    skill.formula().is_ok_and(|f| {
        f.vars()
            .iter()
            .any(|v| matches!(v, Var::TargetCurHp | Var::TargetCurHpRate))
    })
}

/// Nombre maximal de tours alliés d'une suggestion.
const SUGGEST_TURNS: usize = 12;

/// Propose l'ordre de jeu de la vague `wave` (à partir de 1) : la vague est rejouée **sans
/// séquence**. À chaque tour allié, le monstre joue le choix de sa liste de priorités (S1 sans
/// liste) contre le premier ennemi vivant de l'objectif ; effets et boosts s'appliquent comme
/// dans [`simulate`]. On s'arrête au premier tour ennemi d'une vague `one_shot` qui suit un tour
/// allié, à la mort de l'objectif, ou après 12 tours alliés.
///
/// Les vagues d'avant sont jouées avec leur séquence (PV et cooldowns reportés) ; si l'une
/// échoue, l'état reste celui de l'échec. Renvoie les tours alliés dans l'ordre réel, skill non
/// fixé (`slot: None`) et cible jouée. Vide si la vague n'existe pas.
pub fn suggest_sequence(
    plan: &CombatPlan,
    allies: &[Fighter],
    floor: &Floor,
    skills: &Skills,
    wave: usize,
) -> Vec<PlannedTurn> {
    run_waves(
        plan,
        allies,
        floor,
        skills,
        Some(wave),
        false,
        &mut Dice::fixed(),
    )
    .1
}

/// [`simulate`] avec le dé `dice` : un scénario de l'arbre des aléas (`odds.rs`).
pub(super) fn run_with(
    plan: &CombatPlan,
    allies: &[Fighter],
    floor: &Floor,
    skills: &Skills,
    dice: &mut Dice,
) -> Run {
    run_waves(plan, allies, floor, skills, None, false, dice).0
}

/// La boucle commune de [`simulate`] et [`suggest_sequence`] : avec `suggest`, la vague
/// demandée est jouée en mode suggestion et le déroulé s'arrête là. `dice` tire les aléas.
fn run_waves(
    plan: &CombatPlan,
    allies: &[Fighter],
    floor: &Floor,
    skills: &Skills,
    suggest: Option<usize>,
    bound: bool,
    dice: &mut Dice,
) -> (Run, Vec<PlannedTurn>, bool) {
    let mut void = false;
    let mut suggested = Vec::new();
    let mut team: Vec<Unit> = allies.iter().cloned().map(Unit::new).collect();
    // La précision des passifs de l'équipe (Shaina), pour le jet de résistance.
    let ids: Vec<u32> = allies.iter().map(|f| f.master_id).collect();
    for (u, acc) in team.iter_mut().zip(config::precision_accuracy(&ids)) {
        u.f.accuracy += acc;
    }
    let mut run = Run::default();
    for wave in &plan.waves {
        let Some(enemies) = wave.wave.checked_sub(1).and_then(|i| floor.waves.get(i)) else {
            run.waves.push(WaveRun {
                wave: wave.wave,
                status: WaveStatus::Failed(Failure::Invalid(format!(
                    "wave {} is not in {}",
                    wave.wave, floor.name
                ))),
                turns: Vec::new(),
                warnings: Vec::new(),
                margins: Vec::new(),
            });
            break;
        };
        let foes = enemies
            .iter()
            .enumerate()
            .map(|(i, e)| Unit::new(Fighter::from_enemy(e, i, skills)))
            .collect();
        for u in &mut team {
            u.bar = 0;
            u.atb = 0;
            // Changer de salle avance chaque cooldown d'un tour (passif compris) : `ready` est un
            // numéro de tour, l'avancer d'un tour revient à le reculer de 1.
            if wave.wave > 1 {
                for r in &mut u.ready {
                    *r = r.saturating_sub(1);
                }
            }
        }
        let mut battle = Battle {
            plan,
            wave,
            allies: &mut team,
            foes,
            tick: 0,
            next: 0,
            turns: Vec::new(),
            warnings: Vec::new(),
            suggest: (suggest == Some(wave.wave)).then(Vec::new),
            hp_override: None,
            bound,
            void: false,
            no_kill: false,
            dice: &mut *dice,
        };
        let status = battle.play();
        void |= battle.void;
        let margins = if status == WaveStatus::NotComputed {
            Vec::new()
        } else {
            battle.margins()
        };
        let planned = battle.suggest.take();
        let mut warnings = std::mem::take(&mut battle.warnings);
        let turns = battle.turns;
        if status == WaveStatus::NotComputed {
            // Sans séquence, on ne sait pas quels skills ont servi : tout est prêt ensuite.
            for u in &mut team {
                u.ready = [0; 5];
                u.effects.clear();
            }
            warnings.push(format!(
                "wave {} has no sequence: not computed, all skills ready for the next wave",
                wave.wave
            ));
        }
        if let Some(planned) = planned {
            suggested = planned;
            break;
        }
        let failed = matches!(status, WaveStatus::Failed(_));
        run.waves.push(WaveRun {
            wave: wave.wave,
            status,
            turns,
            warnings,
            margins,
        });
        // Une vague ratée avant la vague visée : pas de suggestion (l'état serait faux). La borne
        // s'arrête après la première vague calculée : elle ne borne rien au-delà.
        if failed
            || (bound
                && run
                    .waves
                    .last()
                    .is_some_and(|w| w.status != WaveStatus::NotComputed))
        {
            break;
        }
    }
    (run, suggested, void)
}

/// Une vague en cours.
pub(super) struct Battle<'a> {
    plan: &'a CombatPlan,
    wave: &'a WavePlan,
    pub(super) allies: &'a mut [Unit],
    pub(super) foes: Vec<Unit>,
    tick: u32,
    /// Prochaine entrée de la séquence.
    next: usize,
    turns: Vec<TurnLog>,
    pub(super) warnings: Vec<String>,
    /// Mode suggestion : pas de séquence, les tours alliés joués s'accumulent ici.
    suggest: Option<Vec<PlannedTurn>>,
    /// PV du lanceur pour les coups du tour en cours (sélecteur `low` / `full`).
    pub(super) hp_override: Option<u32>,
    /// `simulate_bound` : la séquence d'une vague `one_shot` se joue dans son ordre.
    pub(super) bound: bool,
    /// `simulate_bound` : le déroulé ne borne plus le vrai.
    void: bool,
    /// Le tour en cours est ` no_kill`.
    no_kill: bool,
    /// Le dé des aléas : debuffs alliés posés ou résistés, alliés d'une attaque groupée.
    pub(super) dice: &'a mut Dice,
}

impl Battle<'_> {
    /// La marge de chaque ennemi de l'objectif (voir [`Margin`]).
    fn margins(&self) -> Vec<Margin> {
        let labels = super::enemy_labels(self.foes.iter().map(|u| u.f.name.as_str()));
        self.wave
            .objective
            .iter()
            .filter_map(|&i| {
                let u = self.foes.get(i)?;
                let (margin, spread2) = match u.kill {
                    Some((over, spread2)) => (over, spread2),
                    None => (-f64::from(u.f.hp), u.spread2),
                };
                Some(Margin {
                    enemy: labels.get(i).cloned().unwrap_or_else(|| u.f.name.clone()),
                    margin,
                    sigma: spread2.sqrt(),
                })
            })
            .collect()
    }

    /// L'objectif est mort. Un objectif vide (`combat::plan` n'en produit jamais) n'a rien à
    /// tuer : il compte comme mort, la vague est réussie d'emblée.
    fn objective_dead(&self) -> bool {
        self.wave
            .objective
            .iter()
            .all(|&i| self.foes.get(i).is_none_or(|e| !e.alive()))
    }

    fn missing(&self) -> Failure {
        Failure::Missing {
            remaining: self
                .wave
                .objective
                .iter()
                .filter_map(|&i| self.foes.get(i))
                .filter(|e| e.alive())
                .map(|e| (e.f.name.clone(), e.f.hp))
                .collect(),
        }
    }

    fn play(&mut self) -> WaveStatus {
        let suggest = self.suggest.is_some();
        let sequence = match &self.wave.sequence {
            _ if suggest => Vec::new(),
            Some(sequence) => sequence.clone(),
            None => return WaveStatus::NotComputed,
        };
        let fail = WaveStatus::Failed;
        if self.objective_dead() {
            return WaveStatus::Cleared;
        }
        if sequence.is_empty() && !suggest {
            return fail(self.missing());
        }
        if self.bound && self.wave.one_shot && !suggest {
            return self.play_bound(&sequence);
        }

        let n = self.allies.len();
        let mut last: Option<usize> = None;
        while self.tick < MAX_TICKS {
            self.tick += 1;
            // Alliés d'abord, puis ennemis : l'ordre des indices départage les égalités.
            let all = self.allies.iter_mut().chain(self.foes.iter_mut());
            for (i, u) in all.enumerate() {
                if !u.alive() {
                    continue;
                }
                if last == Some(i) {
                    u.bar = 0;
                }
                // Le boost donné au tour précédent s'ajoute ici, comme un full boost de
                // `turns.rs`.
                u.bar += 7 * u64::from(u.f.speed) + std::mem::take(&mut u.atb);
            }
            let ready = self
                .allies
                .iter()
                .chain(self.foes.iter())
                .enumerate()
                .filter(|(_, u)| u.alive() && u.bar >= FULL);
            last = ready
                .reduce(|b, c| if c.1.bar > b.1.bar { c } else { b })
                .map(|(i, _)| i);
            // Barres égales entre alliés : le plus à gauche joue, mais le joueur place ses
            // monstres. Celui que la séquence attend joue, avec un avertissement de placement.
            // ponytail: un placement par vague ; deux vagues qui demandent des ordres contraires
            // passent toutes les deux, alors qu'en jeu le placement est le même pour tout l'étage.
            if let (Some(a), Some(want)) = (last, sequence.get(self.next).map(|t| t.actor))
                && a < n
                && want != a
                && self
                    .allies
                    .get(want)
                    .is_some_and(|u| u.alive() && u.bar == self.allies[a].bar)
            {
                let (first, then) = (&self.allies[want].f.name, &self.allies[a].f.name);
                self.warnings.push(format!(
                    "{first} and {then} have the same attack bar: place {first} left of {then}"
                ));
                last = Some(want);
            }
            let Some(actor) = last else { continue };
            if actor < n {
                let turn = if suggest {
                    self.suggested_turn(actor)
                } else {
                    sequence[self.next].clone()
                };
                if let Err(f) = self.ally_turn(actor, &turn) {
                    return fail(f);
                }
                self.next += 1;
                // La cible réellement jouée (celle d'une priorité l'emporte), skill non fixé.
                let played = self.turns.last().and_then(|t| t.target);
                if let (Some(planned), Some(target)) = (self.suggest.as_mut(), played) {
                    planned.push(PlannedTurn {
                        actor,
                        slot: None,
                        target,
                        hp: None,
                        no_kill: false,
                        with: None,
                    });
                }
                if self.objective_dead() {
                    return WaveStatus::Cleared;
                }
                if self.next >= sequence.len().max(if suggest { SUGGEST_TURNS } else { 0 }) {
                    return fail(self.missing());
                }
            } else {
                let foe = actor - n;
                if let Err(f) = self.enemy_turn(foe) {
                    return fail(f);
                }
                // En suggestion, un ennemi qui joue avant tout allié ne coupe pas : la vague ne
                // passera pas en un tour, mais l'ordre des alliés reste utile (le déroulé dira
                // ensuite qui coupe).
                if self.wave.one_shot && !self.objective_dead() && !(suggest && self.next == 0) {
                    let enemy = self.foes[foe].f.name.clone();
                    return fail(Failure::Cut {
                        tick: self.tick,
                        enemy,
                    });
                }
            }
        }
        fail(Failure::Stalled)
    }

    /// `simulate_bound` : la séquence dans son ordre.
    fn play_bound(&mut self, sequence: &[PlannedTurn]) -> WaveStatus {
        for turn in sequence {
            self.tick += 1;
            if let Err(f) = self.ally_turn(turn.actor, turn) {
                return WaveStatus::Failed(f);
            }
            self.next += 1;
            if self.objective_dead() {
                return WaveStatus::Cleared;
            }
        }
        WaveStatus::Failed(self.missing())
    }

    /// Le tour proposé en mode suggestion : le premier ennemi vivant de l'objectif, sinon le
    /// premier ennemi vivant.
    fn suggested_turn(&self, actor: usize) -> PlannedTurn {
        let alive = |i: &usize| self.foes.get(*i).is_some_and(Unit::alive);
        let target = self
            .wave
            .objective
            .iter()
            .copied()
            .find(alive)
            .or_else(|| (0..self.foes.len()).find(alive))
            .unwrap_or(0);
        PlannedTurn {
            actor,
            slot: None,
            target: Target::Enemy(target),
            hp: None,
            no_kill: false,
            with: None,
        }
    }

    fn snapshot(&self, mut log: TurnLog) -> TurnLog {
        log.active = self.active_effects();
        log.allies_hp = self.allies.iter().map(|u| u.f.hp).collect();
        log.enemies_hp = self.foes.iter().map(|u| u.f.hp).collect();
        log
    }

    /// Un tour d'ennemi. Dans une vague `one_shot`, il ne tape pas (la vague est coupée juste
    /// après). Sinon : le skill actif prêt de plus haut slot, sur l'encaisseur (ou le premier
    /// allié vivant), ou sur tous les alliés vivants pour une AoE. Échec si un allié tombe.
    fn enemy_turn(&mut self, foe: usize) -> Result<(), Failure> {
        let me = Target::Enemy(foe);
        self.foes[foe].turns += 1;
        let mut log = TurnLog {
            tick: self.tick,
            actor: me,
            actor_name: self.foes[foe].f.name.clone(),
            slot: None,
            skill: None,
            target: None,
            hits: Vec::new(),
            passive: None,
            together: Vec::new(),
            applied: Vec::new(),
            atb: Vec::new(),
            active: Vec::new(),
            warnings: Vec::new(),
            allies_hp: Vec::new(),
            enemies_hp: Vec::new(),
        };
        if !self.wave.one_shot {
            self.enemy_attack(foe, &mut log);
        }
        self.end_turn(me);
        let log = self.snapshot(log);
        self.turns.push(log);
        match self.allies.iter().find(|u| !u.alive()) {
            Some(dead) if !self.wave.one_shot => Err(Failure::AllyDied {
                ally: dead.f.name.clone(),
            }),
            _ => Ok(()),
        }
    }

    /// Le skill de l'ennemi `foe` : plus haut slot actif (1 à 4) dont le cooldown est écoulé.
    fn enemy_skill(&self, foe: usize) -> Option<(Skill, u8)> {
        let unit = &self.foes[foe];
        unit.f
            .skills
            .iter()
            .filter(|(s, _)| !passives::is_passive(s) && (1..=4).contains(&s.slot))
            .filter(|(s, _)| unit.turns >= unit.ready[s.slot as usize])
            .max_by_key(|(s, _)| s.slot)
            .cloned()
    }

    /// La partie « attaque » d'un tour d'ennemi : choix du skill, dégâts, effets, avertissements.
    fn enemy_attack(&mut self, foe: usize, log: &mut TurnLog) {
        let name = self.foes[foe].f.name.clone();
        // Les passifs des ennemis ne sont pas joués : un avertissement par vague.
        let passive = self
            .foes
            .iter()
            .flat_map(|u| u.f.skills.iter().map(move |(s, _)| (u, s)))
            .find(|(_, s)| passives::is_passive(s))
            .map(|(u, _)| u.f.name.clone());
        let note = format!("wave {}: enemy passives are not modeled", self.wave.wave);
        if let Some(who) = passive
            && !self.warnings.contains(&note)
        {
            self.warnings.push(note);
            log.warnings
                .push(format!("{who}'s passives are not modeled"));
        }
        let Some((skill, level)) = self.enemy_skill(foe) else {
            let note = format!("{name} has no skill in the cache: it does not attack");
            if !self.warnings.contains(&note) {
                self.warnings.push(note);
            }
            log.warnings.push(format!("{name} does not attack"));
            return;
        };
        let unit = &mut self.foes[foe];
        if let Some(cd) = passives::cooldown(&skill, level) {
            unit.ready[skill.slot as usize] = unit.turns + u32::from(cd);
        }
        let living: Vec<usize> = (0..self.allies.len())
            .filter(|&i| self.allies[i].alive())
            .collect();
        let tank = self.plan.tank.filter(|t| living.contains(t));
        let Some(&first) = living.first() else {
            return;
        };
        let aimed = Target::Ally(tank.unwrap_or(first));
        let hit: Vec<usize> = if skill.aoe {
            living
        } else {
            vec![tank.unwrap_or(first)]
        };
        let plan = self.plan_effects(Target::Enemy(foe), aimed, &skill);
        log.hits = self.enemy_strike(foe, &skill, level, &hit, plan.ignore_def);
        let (applied, atb, warnings) = self.apply_effects(Target::Enemy(foe), aimed, plan);
        log.slot = Some(skill.slot as u8);
        log.skill = Some(skill.name);
        log.target = Some(aimed);
        log.applied = applied;
        log.atb = atb;
        log.warnings.extend(warnings);
    }

    /// Les dégâts du skill de l'ennemi sur chacun des alliés `targets`, DEF↓ et marque compris.
    fn enemy_strike(
        &mut self,
        foe: usize,
        skill: &Skill,
        level: u8,
        targets: &[usize],
        ignore_def: bool,
    ) -> Vec<HitLog> {
        let name = self.foes[foe].f.name.clone();
        let attack = match Attack::at_level(skill, level) {
            Ok(Some(a)) => a,
            Ok(None) => return Vec::new(),
            Err(e) => {
                self.warnings
                    .push(format!("{name}'s {}: no damage ({e})", skill.name));
                return Vec::new();
            }
        };
        // ponytail: les coups d'un ennemi ne sont pas découpés (tous ensemble, réductions
        // additives sans plancher par coup) ; voir la dette du simulateur.
        let striker = self.foes[foe].striker();
        let mut hits = Vec::new();
        for &i in targets {
            let ally = &self.allies[i];
            let def = if ignore_def {
                IGNORE_DEF
            } else {
                ally.defense()
            };
            let mut s = attack.strike_enemy(&striker, &ally.f, def);
            if ally.has(EffectKind::Brand) {
                s.damage = (f64::from(s.damage) * (1.0 + MARK)).floor() as u32;
            }
            let guard = self.female_warrior_guard(i, foe);
            if guard < 1.0 {
                s.damage = (f64::from(s.damage) * guard).floor() as u32;
            }
            let ally = &mut self.allies[i];
            ally.f.hp = ally.f.hp.saturating_sub(s.damage);
            hits.push(HitLog {
                target: Target::Ally(i),
                target_name: ally.f.name.clone(),
                damage: s.damage,
                hits: vec![s.damage],
                crit: true,
                crit_rate: s.crit_rate,
                glancing: false,
                hp_left: ally.f.hp,
                alert: None,
            });
        }
        hits
    }

    /// Le tour d'un allié : vérifie l'ordre, choisit skill et cible, consomme le tour.
    fn ally_turn(&mut self, actor: usize, turn: &PlannedTurn) -> Result<(), Failure> {
        if turn.actor != actor {
            let name_of = |i: usize| self.allies.get(i).map_or("?", |u| u.f.name.as_str());
            return Err(Failure::OrderMismatch {
                expected: name_of(turn.actor).to_string(),
                actual: name_of(actor).to_string(),
            });
        }
        let (slot, target) = self.choose(actor, turn)?;
        let low = self.plan.low_hp;
        let unit = &mut self.allies[actor];
        unit.turns += 1;
        // Le sélecteur de PV : « low » met le lanceur à `low_hp` % de ses PV max, « full » à 100 %,
        // pour les coups de ce tour seulement (skill et passif) : ses PV simulés ne changent pas.
        self.hp_override = match turn.hp {
            Some(HpState::Low) => {
                let hp = (f64::from(unit.f.max_hp) * low / 100.0).round() as u32;
                Some(hp.clamp(1, unit.f.max_hp.max(1)))
            }
            Some(HpState::Full) => Some(unit.f.max_hp),
            None => None,
        };
        let skill = unit
            .f
            .skills
            .iter()
            .find(|(s, _)| !passives::is_passive(s) && i16::from(s.slot) == i16::from(slot))
            .map(|(s, _)| s.clone())
            .ok_or_else(|| Failure::NoSkill {
                actor: unit.f.name.clone(),
                slot,
            })?;
        // ponytail: un allié joue ses skills au niveau max, quel que soit son niveau dans
        // l'export (choix de l'utilisateur) : un skill pas au max est simulé trop fort ;
        // `Fighter::skills_not_max` le signale.
        if let Some(cd) = passives::cooldown(&skill, skill.max_level()) {
            unit.ready[usize::from(slot)] = unit.turns + u32::from(cd);
        }
        let actor_name = unit.f.name.clone();
        let foes_alive = self.foes.iter().filter(|u| u.alive()).count();
        let alive_before: Vec<bool> = self.foes.iter().map(Unit::alive).collect();
        self.no_kill = turn.no_kill;
        let plan = self.plan_effects(Target::Ally(actor), target, &skill);
        let mut warnings = Vec::new();
        let together_with = match coop::played_ally_attack(&skill) {
            Some(rule) => {
                match self.coop_allies(actor, &skill, rule, turn.with.as_deref(), &mut warnings) {
                    Ok(allies) => allies,
                    Err(f) => {
                        self.hp_override = None;
                        return Err(f);
                    }
                }
            }
            None => {
                if turn.with.is_some() {
                    warnings.push(format!(
                        "{}: no attack together, with is ignored",
                        skill.name
                    ));
                }
                Vec::new()
            }
        };
        let boost = Boost {
            pct: 0.0,
            low_hp_pct: plan.low_hp_pct,
        };
        let coop_pct = plan.coop_pct;
        // ponytail: les effets (DEF↓ surtout) se posent à la fin du skill, après tous ses coups :
        // aucun coup du skill n'en profite. Dans le jeu, le debuff peut tomber sur un coup
        // précoce et les suivants du même skill en profitent ; on garde le pire cas.
        let hits = self.strike(actor, &skill, target, plan.ignore_def, boost);
        let (mut applied, mut atb, mut more) =
            self.apply_effects(Target::Ally(actor), target, plan);
        warnings.append(&mut more);
        // Les alliés attaquent après le skill et ses effets (le DEF↓ posé leur profite).
        // ponytail: sur une cible morte, ils ne frappent rien (le jeu en choisit peut-être une
        // autre).
        let together = self.attack_together(
            &together_with,
            target,
            coop_pct,
            &mut applied,
            &mut atb,
            &mut warnings,
        );
        self.no_kill = false;
        if turn.no_kill {
            let killed = |i: usize| alive_before[i] && !self.foes[i].alive();
            let victim = match target {
                _ if skill.aoe => (0..self.foes.len()).find(|&i| killed(i)),
                Target::Enemy(i) => Some(i).filter(|&i| killed(i)),
                Target::Ally(_) => None,
            };
            if let Some(i) = victim {
                self.hp_override = None;
                return Err(Failure::Overkill {
                    actor: actor_name,
                    target: super::enemy_labels(self.foes.iter().map(|u| u.f.name.as_str()))
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| self.foes[i].f.name.clone()),
                });
            }
        }
        let passive = if hits.is_empty() {
            None
        } else {
            self.trigger_passive(actor, &mut warnings)
        };
        // Un passif déclenché qui tue fait aussi repartir le compteur : voir `passives.rs`.
        let killed = self.foes.iter().filter(|u| u.alive()).count() < foes_alive;
        // Borne : un kill au tour d'un autre que le porteur d'un passif remis à zéro par un kill
        // pourrait, en vrai, tomber au tour du porteur.
        if self.bound && killed && !passives::resets_on_kill(&self.allies[actor].f) {
            self.void |= self.allies.iter().any(|u| passives::resets_on_kill(&u.f));
        }
        self.reset_passive_on_kill(actor, killed);
        self.hp_override = None;
        self.end_turn(Target::Ally(actor));
        let log = self.snapshot(TurnLog {
            tick: self.tick,
            actor: Target::Ally(actor),
            actor_name,
            slot: Some(slot),
            skill: Some(skill.name),
            target: Some(target),
            hits,
            passive,
            together,
            applied,
            atb,
            active: Vec::new(),
            warnings,
            allies_hp: Vec::new(),
            enemies_hp: Vec::new(),
        });
        self.turns.push(log);
        Ok(())
    }

    /// Les dégâts du skill : sa cible (ou tous les ennemis vivants pour une AoE), chacune avec
    /// son propre calcul. Un skill sans formule, ou visant un allié, ne frappe pas.
    pub(super) fn strike(
        &mut self,
        actor: usize,
        skill: &Skill,
        target: Target,
        ignore_def: bool,
        boost: Boost,
    ) -> Vec<HitLog> {
        // Un skill visant un allié (soin, bouclier, même en AoE) ne frappe personne.
        if matches!(target, Target::Ally(_)) {
            return Vec::new();
        }
        let attack = match Attack::new(skill) {
            Ok(Some(a)) => {
                if self.bound && self.wave.one_shot && reads_target_hp(skill) {
                    self.void = true;
                }
                a
            }
            Ok(None) => return Vec::new(),
            Err(e) => {
                let who = &self.allies[actor].f.name;
                self.warnings
                    .push(format!("{who}'s {}: no damage ({e})", skill.name));
                return Vec::new();
            }
        };
        let targets: Vec<usize> = if skill.aoe {
            (0..self.foes.len())
                .filter(|&i| self.foes[i].alive())
                .collect()
        } else {
            match target {
                Target::Enemy(i) if self.foes[i].alive() => vec![i],
                Target::Enemy(i) => {
                    self.void |= self.bound && self.wave.one_shot;
                    let name = &self.foes[i].f.name;
                    self.warnings.push(format!(
                        "{name} is already dead: {} hits nothing",
                        skill.name
                    ));
                    Vec::new()
                }
                Target::Ally(_) => Vec::new(),
            }
        };
        let mut hits = Vec::new();
        let mut striker = self.allies[actor].striker();
        if let Some(hp) = self.hp_override {
            striker.hp = hp;
        }
        // Borne : les CD 222 et 223 comptent en entier, quels que soient les PV de la cible.
        let bound = self.bound && self.wave.one_shot;
        if bound {
            let mods = &mut striker.gear.mods;
            striker.crit_dmg += mods.high_hp_cd + mods.low_hp_cd;
            mods.high_hp_cd = 0.0;
            mods.low_hp_cd = 0.0;
        }
        // ponytail: les coups restants sur une cible morte sont perdus ; le jeu les reporte
        // peut-être sur un autre ennemi.
        for i in targets {
            let female_warrior = self.female_warrior_pct(actor, i);
            let foe = &mut self.foes[i];
            let def = if ignore_def {
                IGNORE_DEF
            } else {
                foe.defense()
            };
            let brand = foe.has(EffectKind::Brand);
            let mut per_hit: Vec<u32> = Vec::new();
            let mut first_strike = None;
            // Chaque coup relit les PV de la cible, que le précédent a baissés.
            for k in 0..attack.hits() {
                if foe.f.hp == 0 {
                    break;
                }
                // ponytail: la CD de première attaque (411) compte sur le 1er coup de chaque cible,
                // aussi pour une AoE (voir la ligne de dette du simulateur).
                let shot = Shot {
                    slot: skill.slot,
                    aoe: skill.aoe,
                    first: k == 0,
                };
                let mut s = attack.strike(&striker, &foe.f, def, &shot);
                // PV de la cible avant le coup : « à 50 % ou moins ».
                let low = u64::from(foe.f.hp) * 2 <= u64::from(foe.f.max_hp);
                let pct = boost.pct + female_warrior + if low { boost.low_hp_pct } else { 0.0 };
                if pct > 0.0 {
                    s.damage = (f64::from(s.damage) * (1.0 + pct / 100.0)).floor() as u32;
                }
                if brand {
                    s.damage = (f64::from(s.damage) * (1.0 + MARK)).floor() as u32;
                }
                let mut spread = s.spread;
                if pct > 0.0 {
                    spread *= 1.0 + pct / 100.0;
                }
                if brand {
                    spread *= 1.0 + MARK;
                }
                // Borne : un tour ` no_kill` laisse sa cible à 1 PV au moins.
                if bound && self.no_kill {
                    s.damage = s.damage.min(foe.f.hp.saturating_sub(1));
                }
                let before = foe.f.hp;
                foe.f.hp = foe.f.hp.saturating_sub(s.damage);
                foe.spread2 += spread * spread;
                if before > 0 && foe.f.hp == 0 {
                    foe.kill = Some((f64::from(s.damage - before), foe.spread2));
                }
                per_hit.push(s.damage);
                first_strike.get_or_insert(s);
            }
            let Some(s) = first_strike else { continue };
            let alert = (!s.crit).then(|| {
                format!(
                    "no crit: crit rate {} < 100 against {}",
                    s.crit_rate, foe.f.name
                )
            });
            hits.push(HitLog {
                target: Target::Enemy(i),
                target_name: foe.f.name.clone(),
                damage: per_hit.iter().sum(),
                hits: per_hit,
                crit: s.crit,
                crit_rate: s.crit_rate,
                glancing: s.glancing,
                hp_left: foe.f.hp,
                alert,
            });
        }
        hits
    }

    fn target_exists(&self, t: Target) -> bool {
        match t {
            Target::Ally(i) => i < self.allies.len(),
            Target::Enemy(i) => i < self.foes.len(),
        }
    }

    fn target_has_def_break(&self, t: Target) -> bool {
        match t {
            Target::Ally(i) => self.allies[i].has_def_break(),
            Target::Enemy(i) => self.foes[i].has_def_break(),
        }
    }

    /// Le skill est-il prêt pour le prochain tour de `actor` ?
    fn usable(&self, actor: usize, slot: u8) -> bool {
        let u = &self.allies[actor];
        u.f.skill(slot).is_some() && u.turns + 1 >= u.ready[usize::from(slot)]
    }

    /// Slot et cible du tour. Un slot écrit est imposé (absent ou en cooldown : échec). Sans slot,
    /// la première entrée de la liste de priorités dont le skill est prêt, dont la condition
    /// tient et dont la cible existe dans la vague ; sans liste, S1. La cible d'une priorité
    /// l'emporte sur celle de la séquence ; sans elle, c'est celle du tour.
    fn choose(&mut self, actor: usize, turn: &PlannedTurn) -> Result<(u8, Target), Failure> {
        let unit = &self.allies[actor];
        if !self.target_exists(turn.target) {
            return Err(Failure::Invalid(format!(
                "wave {}: {} targets a unit that does not exist",
                self.wave.wave, unit.f.name
            )));
        }
        if let Some(slot) = turn.slot {
            return self.forced(actor, slot, turn.target);
        }
        let list: &[Priority] = self.plan.priorities.get(actor).map_or(&[], |l| l);
        if list.is_empty() {
            return self.forced(actor, 1, turn.target);
        }
        for p in list {
            if !(1..=4).contains(&p.slot) || !self.usable(actor, p.slot) {
                continue;
            }
            let target = match &p.target {
                None => turn.target,
                Some(PriorityTarget::Ally(i)) => Target::Ally(*i),
                Some(PriorityTarget::Enemy { name, number }) => {
                    match resolve_enemy(self.foes.iter().map(|u| u.f.name.as_str()), name, *number)
                        .map_err(Failure::Invalid)?
                    {
                        Some(i) => Target::Enemy(i),
                        None => continue,
                    }
                }
            };
            if !self.target_exists(target) {
                continue;
            }
            // Borne : une condition lue sur un ennemi mort ici, vivant peut-être en vrai, peut
            // choisir un autre skill (les effets d'AoE ne tombent que sur les vivants).
            if self.bound
                && self.wave.one_shot
                && p.condition.is_some()
                && matches!(target, Target::Enemy(i) if !self.foes[i].alive())
            {
                self.void = true;
            }
            let holds = match p.condition {
                None => true,
                Some(Condition::DefBreak) => self.target_has_def_break(target),
                Some(Condition::NoDefBreak) => !self.target_has_def_break(target),
            };
            if holds {
                return Ok((p.slot, target));
            }
        }
        Err(Failure::NoPriority {
            actor: unit.f.name.clone(),
        })
    }

    /// Un slot imposé (écrit, ou S1 sans liste) : absent ou en cooldown, c'est un échec.
    fn forced(&self, actor: usize, slot: u8, target: Target) -> Result<(u8, Target), Failure> {
        let unit = &self.allies[actor];
        if unit.f.skill(slot).is_none() {
            return Err(Failure::NoSkill {
                actor: unit.f.name.clone(),
                slot,
            });
        }
        if !self.usable(actor, slot) {
            return Err(Failure::OnCooldown {
                actor: unit.f.name.clone(),
                slot,
                ready_turn: unit.ready[usize::from(slot)],
            });
        }
        Ok((slot, target))
    }
}
