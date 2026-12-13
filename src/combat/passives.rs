//! Table des passifs, écrite à la main et indexée par nom de skill : SWARFARM ne donne pas leur
//! déclencheur sous une forme exploitable. Un passif n'est jamais choisi comme skill actif.

use super::engine::{Battle, Boost, HitLog};
use super::plan::Target;
use crate::skills::Skill;

/// Teshar S3 : après une attaque à son tour, une frappe AoE de plus ; cooldown remis à zéro si
/// un ennemi meurt de ses coups ce tour-là.
pub const TEMPEST: &str = "Tempest (Passive)";

/// SWARFARM garde deux « Tempest (Passive) » : l'un a la formule 3,7 × ATK, l'autre aucune.
/// Sans formule, on prend celle-ci.
const TEMPEST_MULTIPLIER: f64 = 3.7;

/// Shaina S3 *Precision* (com2us 12612) : « Weakens the enemy's Defense for 1 turn with every
/// attack » (sw-database, summonerswarskyarena.info, vérifié le 2026-12-13). Sa précision +25 %
/// est comptée par `config::PRECISION_ACC`.
pub const PRECISION: u32 = 12612;

/// Le combattant pose-t-il DEF↓ 1 tour à chaque attaque (Shaina) ?
pub(super) fn breaks_def_on_attack(f: &super::Fighter) -> bool {
    f.skills.iter().any(|(s, _)| s.com2us_id == PRECISION)
}

/// Les coups d'un passif déclenché.
#[derive(Debug, Clone, PartialEq)]
pub struct PassiveLog {
    pub skill: String,
    pub hits: Vec<HitLog>,
}

/// Vrai pour un skill passif : le drapeau SWARFARM (parfois faux, comme sur un des
/// « Tempest (Passive) ») ou un nom de la table.
pub fn is_passive(skill: &Skill) -> bool {
    skill.passive || skill.name == TEMPEST
}

/// Le combattant a-t-il un passif remis à zéro quand un ennemi meurt à son tour (Tempest) ?
pub(super) fn resets_on_kill(f: &super::Fighter) -> bool {
    f.skills.iter().any(|(s, _)| s.name == TEMPEST)
}

/// Le cooldown du skill à son niveau : celui du niveau max (montées comprises) ou de base.
pub(super) fn cooldown(skill: &Skill, level: u8) -> Option<u8> {
    if level >= skill.max_level() {
        skill.cooltime_at_max()
    } else {
        skill.cooltime
    }
}

impl Battle<'_> {
    /// Déclenche *Tempest* si l'allié `actor` l'a et qu'il est prêt, après une attaque de son tour.
    pub(super) fn trigger_passive(
        &mut self,
        actor: usize,
        warnings: &mut Vec<String>,
    ) -> Option<PassiveLog> {
        let unit = &self.allies[actor];
        let found = unit
            .f
            .skills
            .iter()
            .find(|(s, _)| s.name == TEMPEST)
            .map(|(s, _)| s.clone())?;
        if unit.turns < unit.ready[0] {
            return None;
        }
        let mut skill = found;
        skill.aoe = true;
        if skill.multiplier_formula_raw.is_empty() {
            skill.multiplier_formula_raw = vec![vec![
                serde_json::json!("ATK"),
                "*".into(),
                TEMPEST_MULTIPLIER.into(),
            ]];
        }
        let before = self.warnings.len();
        let hits = self.strike(actor, &skill, Target::Enemy(0), false, Boost::default());
        warnings.extend(self.warnings.drain(before..));
        if hits.is_empty() {
            return None;
        }
        // ponytail: un allié joue ses skills au niveau max (voir `engine::ally_turn`).
        let cd = cooldown(&skill, skill.max_level()).map_or(0, u32::from);
        let unit = &mut self.allies[actor];
        unit.ready[0] = unit.turns + cd;
        Some(PassiveLog {
            skill: skill.name,
            hits,
        })
    }

    /// Un ennemi est mort de ses coups ce tour-là : *Tempest* est de nouveau prêt.
    pub(super) fn reset_passive_on_kill(&mut self, actor: usize, killed: bool) {
        let unit = &mut self.allies[actor];
        if killed && unit.f.skills.iter().any(|(s, _)| s.name == TEMPEST) {
            unit.ready[0] = 0;
        }
    }
}
