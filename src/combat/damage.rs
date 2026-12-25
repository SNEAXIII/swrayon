//! Dégâts d'un coup allié, au pire cas : formule du skill, bonus des montées au max, nombre de
//! coups, crit par cible (avantage d'élément compris), DEF de la cible, variance alliée.
//!
//! Même formule que `derived::DerivedCriteria::values` : `damage::hit` ; ici le crit est décidé
//! cible par cible au lieu d'une espérance, et les variables de combat (PV courants) sont remplies.

use super::engine::Fighter;
use super::{ALLY_VARIANCE, ENEMY_VARIANCE, GLANCING, VARIANCE_SIGMA};
use crate::damage::{self, Crit, HitInput};
pub use crate::damage::{def_factor, element_cr};
use crate::skills::{Formula, Skill, Vars};

/// Le skill prêt à frapper : formule décodée, bonus au niveau max, coups.
pub struct Attack {
    formula: Formula,
    bonus: f64,
    hits: u32,
}

/// Un coup sur une cible : un seul coup du skill pour un allié, tous les coups ensemble pour un
/// ennemi.
#[derive(Debug, Clone, PartialEq)]
pub struct Strike {
    /// Dégâts arrondis à l'inférieur.
    pub damage: u32,
    /// Écart type des dégâts dû à la variance (la part du skill, pas les dégâts en plus
    /// d'artefact), écrasement compris ; 0 pour un coup ennemi (pire cas fixe).
    pub spread: f64,
    pub crit: bool,
    /// CR atteint contre cette cible, élément compris.
    pub crit_rate: f64,
    pub glancing: bool,
}

/// Le contexte d'un coup allié : ce que les artefacts lisent du skill.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    /// Slot du skill, passif compris : les CD de slot (400–403, 410) et 411 jouent aussi sur un
    /// passif qui fait des dégâts (l'AoE du S3 de Teshar).
    pub slot: i8,
    pub aoe: bool,
    /// Premier coup du skill sur cette cible (CD de première attaque, 411).
    pub first: bool,
}

/// Ce que `raw` change selon le camp qui frappe.
struct Side {
    crit: bool,
    variance: f64,
    crit_dmg: f64,
    dmg_pct: f64,
    additional: f64,
    /// Réduction des dégâts reçus, en fraction (0 à 1).
    reduction: f64,
    /// Coups comptés dans la formule : tous (ennemi) ou un seul (allié, coup par coup).
    hits: u32,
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

    /// Nombre de coups du skill.
    pub fn hits(&self) -> u32 {
        self.hits
    }

    /// Un coup de `attacker` sur `target` ; `target_def` est la DEF de combat de la cible (DEF↓
    /// compris). Les PV des deux servent aux variables de combat et aux CD 222 et 223, **au
    /// moment du coup** : l'appelant baisse ceux de la cible entre deux coups. La valeur de la
    /// formule est celle d'un coup (comme `damage::hit`, qui la multiplie par les coups).
    pub fn strike(
        &self,
        attacker: &Fighter,
        target: &Fighter,
        target_def: f64,
        shot: &Shot,
    ) -> Strike {
        let bonus_cr = element_cr(&attacker.element, &target.element);
        let crit_rate = attacker.crit_rate + bonus_cr;
        let crit = crit_rate >= 100.0;
        let glancing = bonus_cr < 0.0;
        let mods = &attacker.gear.mods;
        let rate = rate(target.hp, target.max_hp);
        let mut cd = attacker.crit_dmg + mods.high_hp_cd * rate + mods.low_hp_cd * (1.0 - rate);
        if let Some(i) = usize::try_from(i16::from(shot.slot) - 1)
            .ok()
            .filter(|&i| i < 4)
        {
            cd += mods.skill_cd[i];
        }
        if !shot.aoe {
            cd += mods.single_cd;
        }
        if shot.first {
            cd += mods.first_hit_cd;
        }
        let side = Side {
            crit,
            variance: ALLY_VARIANCE,
            crit_dmg: cd,
            dmg_pct: (mods.dmg_vs(Some(&target.element)) + attacker.gear.relic.dmg_pct) / 100.0,
            additional: mods.additional_per_hit(
                f64::from(attacker.max_hp),
                f64::from(attacker.atk),
                f64::from(attacker.def),
                f64::from(attacker.speed),
            ),
            reduction: 0.0,
            hits: 1,
        };
        let (varying, fixed) = self.parts(attacker, target, target_def, &side);
        let glance = if glancing { 1.0 - GLANCING } else { 1.0 };
        Strike {
            damage: finish(varying + fixed, glancing),
            spread: varying * glance * VARIANCE_SIGMA,
            crit,
            crit_rate,
            glancing,
        }
    }

    /// Le coup d'un ennemi, au pire cas pour l'équipe : toujours critique, haut de la variance,
    /// jamais écrasé (l'élément ne joue pas). Les artefacts de l'allié `target` le réduisent : CD
    /// reçu (214, en points de CD), dégâts reçus de l'élément de l'ennemi (305–309) et Resolute,
    /// additifs.
    pub fn strike_enemy(&self, attacker: &Fighter, target: &Fighter, target_def: f64) -> Strike {
        let mods = &target.gear.mods;
        let reduction = mods.received_from(&attacker.element) + target.gear.relic.reduction;
        let side = Side {
            crit: true,
            variance: ENEMY_VARIANCE,
            crit_dmg: (attacker.crit_dmg - mods.cd_received).max(0.0),
            dmg_pct: 0.0,
            additional: 0.0,
            reduction: (reduction / 100.0).clamp(0.0, 1.0),
            hits: self.hits,
        };
        let (varying, fixed) = self.parts(attacker, target, target_def, &side);
        Strike {
            damage: finish(varying + fixed, false),
            spread: 0.0,
            crit: true,
            crit_rate: 100.0,
            glancing: false,
        }
    }

    /// `damage::hit` sur les stats de combat, avant écrasement.
    /// Les dégâts du coup en deux parts : celle que la variance touche (le skill), et les dégâts
    /// en plus d'artefact, fixes ; la réduction des dégâts reçus touche les deux.
    fn parts(
        &self,
        attacker: &Fighter,
        target: &Fighter,
        target_def: f64,
        side: &Side,
    ) -> (f64, f64) {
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
        let varying = damage::hit(&HitInput {
            formula: self.formula.eval(&vars),
            skillups: self.bonus,
            hits: side.hits,
            crit: if side.crit { Crit::Always } else { Crit::Never },
            crit_dmg: side.crit_dmg / 100.0,
            dmg_pct: side.dmg_pct,
            target_def,
            variance: side.variance,
            additional: 0.0,
        });
        let fixed = side.additional * f64::from(side.hits);
        let kept = 1.0 - side.reduction;
        (varying * kept, fixed * kept)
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
