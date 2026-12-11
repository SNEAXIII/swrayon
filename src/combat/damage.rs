//! Dégâts d'un coup allié, au pire cas : formule du skill, bonus des montées au max, nombre de
//! coups, crit par cible (avantage d'élément compris), DEF de la cible, variance alliée.
//!
//! Même calcul que `derived::DerivedCriteria::values` (formule, bonus, coups, facteur de DEF) ;
//! ici le crit est décidé cible par cible au lieu d'une espérance, et les variables de combat
//! (PV courants) sont remplies.

use super::engine::Fighter;
use super::{ALLY_VARIANCE, ELEMENT_CR, ENEMY_VARIANCE, GLANCING};
use crate::config::element_beats;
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

/// Part des dégâts qui passent la DEF : `1000 / (1140 + 3,5 × DEF)`.
pub fn def_factor(def: f64) -> f64 {
    1000.0 / (1140.0 + 3.5 * def)
}

/// Bonus de CR de l'élément de `attacker` contre `target` : +15, −15 ou 0 (Pure neutre ;
/// Lumière et Ténèbres s'avantagent l'une l'autre).
pub fn element_cr(attacker: &str, target: &str) -> f64 {
    match (
        element_beats(attacker, target),
        element_beats(target, attacker),
    ) {
        (true, _) => ELEMENT_CR,
        (false, true) => -ELEMENT_CR,
        _ => 0.0,
    }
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
        let damage = self.raw(attacker, target, target_def, ALLY_VARIANCE);
        Strike {
            damage: finish(damage, crit, attacker.crit_dmg, glancing),
            crit,
            crit_rate,
            glancing,
        }
    }

    /// Le coup d'un ennemi, au pire cas pour l'équipe : toujours critique, haut de la variance,
    /// jamais écrasé (l'élément ne joue pas).
    pub fn strike_enemy(&self, attacker: &Fighter, target: &Fighter, target_def: f64) -> Strike {
        let damage = self.raw(attacker, target, target_def, ENEMY_VARIANCE);
        Strike {
            damage: finish(damage, true, attacker.crit_dmg, false),
            crit: true,
            crit_rate: 100.0,
            glancing: false,
        }
    }

    /// Formule, bonus, coups, DEF de la cible et variance, avant crit et écrasement.
    fn raw(&self, attacker: &Fighter, target: &Fighter, target_def: f64, variance: f64) -> f64 {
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
        self.formula.eval(&vars)
            * (1.0 + self.bonus)
            * f64::from(self.hits)
            * def_factor(target_def)
            * variance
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

/// Crit et écrasement appliqués, arrondi à l'inférieur (un résultat négatif ou NaN donne 0).
fn finish(mut damage: f64, crit: bool, crit_dmg: f64, glancing: bool) -> u32 {
    if crit {
        damage *= 1.0 + crit_dmg / 100.0;
    }
    if glancing {
        damage *= 1.0 - GLANCING;
    }
    damage.floor() as u32
}
