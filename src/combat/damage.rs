//! Dégâts d'un coup allié, au pire cas : formule du skill, bonus des montées au max, nombre de
//! coups, crit par cible (avantage d'élément compris), DEF de la cible, variance alliée.
//!
//! Même formule que `derived::DerivedCriteria::values` : `damage::hit` ; ici le crit est décidé
//! cible par cible au lieu d'une espérance, et les variables de combat (PV courants) sont remplies.

use super::engine::Fighter;
use super::{ALLY_VARIANCE, ENEMY_VARIANCE, GLANCING};
use crate::damage::{self, Crit, HitInput};
pub use crate::damage::{def_factor, element_cr};
use crate::skills::{Formula, Skill, Vars};

/// Le skill prêt à frapper : formule décodée, bonus au niveau max, coups.
pub struct Attack {
    formula: Formula,
    bonus: f64,
    hits: u32,
}

/// Un coup sur une cible (tous les coups du skill ensemble).
#[derive(Debug, Clone, PartialEq)]
pub struct Strike {
    /// Dégâts arrondis à l'inférieur.
    pub damage: u32,
    pub crit: bool,
    /// CR atteint contre cette cible, élément compris.
    pub crit_rate: f64,
    pub glancing: bool,
}

impl Attack {
    /// `Ok(None)` : le skill ne fait pas de dégâts (pas de formule) ; `Err` : formule illisible
    /// ou non gérée.
    pub fn new(skill: &Skill) -> Result<Option<Attack>, String> {
        Self::at_level(skill, skill.max_level())
    }

    /// Comme [`Attack::new`], avec les montées de dégâts jusqu'à `level` (un ennemi joue son
    /// skill au niveau de son `Fighter`).
    pub fn at_level(skill: &Skill, level: u8) -> Result<Option<Attack>, String> {
        if skill.multiplier_formula_raw.is_empty() {
            return Ok(None);
        }
        Ok(Some(Attack {
            formula: skill.formula()?,
            bonus: skill.damage_bonus(level),
            hits: skill.hits(),
        }))
    }

    /// Les dégâts de `attacker` sur `target` ; `target_def` est la DEF de combat de la cible
    /// (DEF↓ compris, tâche 6). Les PV servent aux variables de combat, au moment du coup.
    pub fn strike(&self, attacker: &Fighter, target: &Fighter, target_def: f64) -> Strike {
        let bonus_cr = element_cr(&attacker.element, &target.element);
        let crit_rate = attacker.crit_rate + bonus_cr;
        let crit = crit_rate >= 100.0;
        let glancing = bonus_cr < 0.0;
        let damage = self.raw(attacker, target, target_def, crit, ALLY_VARIANCE);
        Strike {
            damage: finish(damage, glancing),
            crit,
            crit_rate,
            glancing,
        }
    }

    /// Le coup d'un ennemi, au pire cas pour l'équipe : toujours critique, haut de la variance,
    /// jamais écrasé (l'élément ne joue pas).
    pub fn strike_enemy(&self, attacker: &Fighter, target: &Fighter, target_def: f64) -> Strike {
        let damage = self.raw(attacker, target, target_def, true, ENEMY_VARIANCE);
        Strike {
            damage: finish(damage, false),
            crit: true,
            crit_rate: 100.0,
            glancing: false,
        }
    }

    /// `damage::hit` sur les stats de combat, avant écrasement.
    fn raw(
        &self,
        attacker: &Fighter,
        target: &Fighter,
        target_def: f64,
        crit: bool,
        variance: f64,
    ) -> f64 {
        let vars = Vars {
            atk: f64::from(attacker.atk),
            hp: f64::from(attacker.max_hp),
            def: f64::from(attacker.def),
            spd: f64::from(attacker.speed),
            // ponytail: un `Fighter` n'a pas de niveau ; aucune formule de dégâts n'en dépend
            // (seulement des boucliers et des soins).
            level: 0.0,
            target_hp: f64::from(target.max_hp),
            target_def,
            target_spd: f64::from(target.speed),
            target_cur_hp_rate: rate(target.hp, target.max_hp),
            attack_cur_hp_rate: rate(attacker.hp, attacker.max_hp),
            target_cur_hp: f64::from(target.hp),
            attack_cur_hp: f64::from(attacker.hp),
            attack_loss_hp: f64::from(attacker.max_hp.saturating_sub(attacker.hp)),
        };
        damage::hit(&HitInput {
            formula: self.formula.eval(&vars),
            skillups: self.bonus,
            hits: self.hits,
            crit: if crit { Crit::Always } else { Crit::Never },
            crit_dmg: attacker.crit_dmg / 100.0,
            // ponytail: ni DMG% d'élément ni dégâts en plus avant la tâche 9 (le simulateur ne
            // joue pas encore l'équipement).
            dmg_pct: 0.0,
            target_def,
            variance,
            additional: 0.0,
        })
    }
}

/// PV courants sur PV max (0 si le max est nul).
fn rate(hp: u32, max: u32) -> f64 {
    if max == 0 {
        0.0
    } else {
        f64::from(hp) / f64::from(max)
    }
}

/// Écrasement appliqué, arrondi à l'inférieur (un résultat négatif ou NaN donne 0).
fn finish(mut damage: f64, glancing: bool) -> u32 {
    if glancing {
        damage *= 1.0 - GLANCING;
    }
    damage.floor() as u32
}
