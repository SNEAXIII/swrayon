//! Simulateur de combat : tours, dégâts et effets d'une équipe contre un étage
//! (règles : `docs/simulateur-combat.md`).

pub mod coop;
pub mod damage;
pub mod effects;
pub mod engine;
pub mod fighters;
pub mod odds;
pub mod passives;
pub mod plan;
pub mod render;

pub use engine::{
    Failure, Fighter, FighterGear, HitLog, Margin, Run, TurnLog, WaveRun, WaveStatus,
    resolve_enemy, simulate, simulate_bound, suggest_sequence,
};

pub use coop::{CoopLog, partners};
pub use effects::{ActiveEffect, AtbChange, EffectKind};
pub use fighters::{Member, assemble, fighter, fighters, team_members};
pub use odds::{
    Cause, Dice, Odds, SCENARIO_CAP, Scenario, clear_chance, margins_text, normal_cdf, odds,
    percent, render_odds, replay,
};
pub use passives::{PassiveLog, is_passive};
pub use render::{enemy_labels, render};

pub use plan::{
    CombatPlan, Condition, PlannedTurn, Priority, PriorityTarget, Target, WavePlan,
    format_priority, format_turn, parse_priority_entry, parse_turn_entry, plan,
};

/// DEF↓ : la DEF de la cible perd 70 %.
pub const DEF_BREAK: f64 = 0.70;
/// ATK↑ : +50 % de l'ATK de combat.
pub const ATK_UP: f64 = 0.50;
/// Marque : +25 % de dégâts reçus.
pub const MARK: f64 = 0.25;
/// Ignore DEF : la DEF de la cible compte pour 0.
pub const IGNORE_DEF: f64 = 0.0;
/// Variance des coups alliés : la moyenne (×1). L'écart dû à la variance est compté à part
/// (`VARIANCE_SIGMA`, `odds.rs`).
pub const ALLY_VARIANCE: f64 = 1.0;
/// Écart type relatif de la variance d'un coup : loi triangulaire sur ±2,8 % (swcalc), écart
/// type 2,8 % / √6.
// ponytail: ±2,8 % pour tous les skills ; swcalc donne ±2,35 % pour ceux sur les PV max de la
// cible.
pub const VARIANCE_SIGMA: f64 = 0.028 / 2.449_489_742_783_178;
/// Variance au pire cas : les coups ennemis valent ×1,028 (sans écart compté).
pub const ENEMY_VARIANCE: f64 = 1.028;
/// Écrasé : −30 % de dégâts.
pub const GLANCING: f64 = 0.30;
/// Avantage d'élément : ±15 points de taux de critique.
pub const ELEMENT_CR: f64 = 15.0;
/// Dégâts critiques de base des ennemis.
pub const ENEMY_BASE_CD: f64 = 50.0;
