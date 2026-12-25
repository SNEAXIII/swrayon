//! Attaques groupées (« Ally Attack » de SWARFARM) et passif *Female Warrior* de Sabrina.
//!
//! Un skill qui porte l'effet `Ally Attack` fait attaquer des alliés avec le lanceur, après ses
//! coups : chacun joue son S1 sur la même cible, avec ses propres stats, ses artefacts (les
//! effets de S1 comptent) et ses passifs (DEF↓ de Shaina). La note de l'effet dit qui peut
//! venir : « 1 Boomerang Warrior », « 1 Chakram Dancer », ou « Up to 3 based on defense » (Team
//! Up d'Icaru, n'importe quel allié). Le ` with` du tour choisit les alliés, pour simuler le pire
//! cas ; sans lui, le premier allié possible dans l'ordre des membres.

use super::effects::{ActiveEffect, AtbChange};
use super::engine::{Battle, Boost, Failure, Fighter, HitLog};
use super::odds::Outcome;
use super::passives;
use super::plan::Target;
use crate::skills::Skill;

/// Famille des Chakram Dancers (Talia 21911, Shaina 21912) : `master_id / 100`.
pub const CHAKRAM_DANCER: u32 = 219;
/// Famille des Boomerang Warriors (Sabrina 22011).
pub const BOOMERANG_WARRIOR: u32 = 220;
/// Sabrina S3 *Female Warrior* (com2us 12711) : +20 % de dégâts sur un ennemi sans effet
/// bénéfique, pour elle et pour les Chakram Dancers alliés ; −20 % de dégâts reçus d'un ennemi
/// qui a un effet bénéfique (SWARFARM, sw-database, lus le 2026-12-13).
pub const FEMALE_WARRIOR: u32 = 12711;
/// Le bonus et la réduction de *Female Warrior*, en %.
pub const FEMALE_WARRIOR_PCT: f64 = 20.0;

/// Les coups d'un allié qui attaque avec le lanceur.
#[derive(Debug, Clone, PartialEq)]
pub struct CoopLog {
    /// Indice de l'allié dans l'équipe.
    pub ally: usize,
    pub ally_name: String,
    /// Le skill qu'il joue (son S1).
    pub skill: String,
    pub hits: Vec<HitLog>,
}

/// Qui peut attaquer avec un skill, et combien au plus.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AllyAttack {
    /// La famille exigée ; `None` : n'importe quel allié.
    family: Option<u32>,
    max: usize,
}

/// L'attaque groupée du skill, s'il en a une.
pub(super) fn ally_attack(skill: &Skill) -> Option<AllyAttack> {
    let e = skill.effects.iter().find(|e| e.name == "Ally Attack")?;
    let note = e.note.as_deref().unwrap_or("");
    let family = if note.contains("Boomerang Warrior") {
        Some(BOOMERANG_WARRIOR)
    } else if note.contains("Chakram Dancer") {
        Some(CHAKRAM_DANCER)
    } else {
        None
    };
    let max = match family {
        Some(_) => 1,
        None => e.quantity.map_or(1, |q| q.round().max(1.0) as usize),
    };
    Some(AllyAttack { family, max })
}

impl AllyAttack {
    /// Un allié de la famille `family` (0 si inconnue) peut-il venir ?
    fn admits(self, family: u32) -> bool {
        self.family.is_none_or(|f| f == family)
    }
}

/// Pour l'éditeur : les membres qui peuvent attaquer avec `actor` quand il joue `skill`, et
/// combien au plus ; `None` si le skill n'a pas d'attaque groupée. `families` : la famille
/// (`master_id / 100`, 0 si inconnue) de chaque membre.
pub fn partners(skill: &Skill, actor: usize, families: &[u32]) -> Option<(Vec<usize>, usize)> {
    let rule = played_ally_attack(skill)?;
    let fits = (0..families.len())
        .filter(|&i| i != actor && rule.admits(families[i]))
        .collect();
    Some((fits, rule.max))
}

/// La famille d'un combattant (0 si inconnue).
fn family(f: &Fighter) -> u32 {
    f.master_id / 100
}

fn has_skill(f: &Fighter, com2us_id: u32) -> bool {
    f.skills.iter().any(|(s, _)| s.com2us_id == com2us_id)
}

impl Battle<'_> {
    /// Les alliés qui attaquent avec `actor` pour `rule` : ceux de `with` (vérifiés), sinon le
    /// premier allié vivant possible dans l'ordre des membres. Quand le dé explore les aléas, ils
    /// sont tirés parmi les alliés vivants possibles, chaque groupe à probabilité égale, autant
    /// que `with` en nomme (un sans `with`) ; la première issue est celle du dé fixe.
    // ponytail: sans ` with`, un seul allié, même pour le Team Up d'Icaru (« jusqu'à 3 selon sa
    // DEF », seuils inconnus) : écrire ` with` pour en simuler plus. Tirage à probabilités
    // égales, non vérifié en jeu.
    pub(super) fn coop_allies(
        &mut self,
        actor: usize,
        skill: &Skill,
        rule: AllyAttack,
        with: Option<&[usize]>,
        warnings: &mut Vec<String>,
    ) -> Result<Vec<usize>, Failure> {
        let fixed = self.fixed_coop_allies(actor, skill, rule, with, warnings)?;
        if !self.dice.explores() {
            return Ok(fixed);
        }
        let candidates: Vec<usize> = (0..self.allies.len())
            .filter(|&i| i != actor && rule.admits(family(&self.allies[i].f)))
            .filter(|&i| self.allies[i].alive())
            .collect();
        let n = with
            .map_or(1, <[usize]>::len)
            .min(rule.max)
            .min(candidates.len());
        let mut groups = combinations(&candidates, n);
        if groups.len() < 2 {
            return Ok(fixed);
        }
        // Le groupe du dé fixe d'abord, s'il est tirable.
        if let Some(k) = groups.iter().position(|g| *g == fixed) {
            groups.swap(0, k);
        }
        let who = self.allies[actor].f.name.clone();
        let p = 1.0 / groups.len() as f64;
        let outcomes = groups
            .iter()
            .map(|g| {
                let names: Vec<&str> = g.iter().map(|&i| self.allies[i].f.name.as_str()).collect();
                Outcome {
                    probability: p,
                    label: format!("{who}'s {} with {}", skill.name, names.join(", ")),
                    notable: true,
                }
            })
            .collect();
        let chosen = self.dice.roll(outcomes);
        Ok(groups.swap_remove(chosen))
    }

    /// Les alliés du dé fixe : ceux de `with` (vérifiés), sinon le premier allié vivant possible.
    fn fixed_coop_allies(
        &self,
        actor: usize,
        skill: &Skill,
        rule: AllyAttack,
        with: Option<&[usize]>,
        warnings: &mut Vec<String>,
    ) -> Result<Vec<usize>, Failure> {
        let fits = |i: usize| {
            i != actor && i < self.allies.len() && rule.admits(family(&self.allies[i].f))
        };
        let Some(with) = with else {
            return Ok((0..self.allies.len())
                .filter(|&i| fits(i) && self.allies[i].alive())
                .take(1)
                .collect());
        };
        let who = &self.allies[actor].f.name;
        if with.len() > rule.max {
            return Err(Failure::Invalid(format!(
                "{who}'s {} attacks with {} allies at most, not {}",
                skill.name,
                rule.max,
                with.len()
            )));
        }
        let mut allies = Vec::new();
        for &i in with {
            let name = self.allies.get(i).map_or("?", |u| u.f.name.as_str());
            if !fits(i) {
                return Err(Failure::Invalid(format!(
                    "{name} cannot attack together with {who}'s {}",
                    skill.name
                )));
            }
            if self.allies[i].alive() {
                allies.push(i);
            } else {
                warnings.push(format!("{name} is dead: does not attack together"));
            }
        }
        Ok(allies)
    }

    /// Chaque allié de `allies` joue son S1 sur `target` après le skill du lanceur, avec `pct`
    /// % de dégâts en plus (Talia S3) ; ses effets (passifs compris) se posent après ses coups.
    pub(super) fn attack_together(
        &mut self,
        allies: &[usize],
        target: Target,
        pct: f64,
        applied: &mut Vec<ActiveEffect>,
        atb: &mut Vec<AtbChange>,
        warnings: &mut Vec<String>,
    ) -> Vec<CoopLog> {
        // Le sélecteur de PV ne vaut que pour le lanceur.
        let hp_override = self.hp_override.take();
        let mut logs = Vec::new();
        for &a in allies {
            let Some(s1) = self.allies[a].f.skill(1).cloned() else {
                let name = &self.allies[a].f.name;
                warnings.push(format!("{name} has no S1: does not attack together"));
                continue;
            };
            let plan = self.plan_effects(Target::Ally(a), target, &s1);
            let boost = Boost {
                pct,
                low_hp_pct: plan.low_hp_pct,
            };
            let hits = self.strike(a, &s1, target, plan.ignore_def, boost);
            let (on, bar, mut w) = self.apply_effects(Target::Ally(a), target, plan);
            applied.extend(on);
            atb.extend(bar);
            warnings.append(&mut w);
            logs.push(CoopLog {
                ally: a,
                ally_name: self.allies[a].f.name.clone(),
                skill: s1.name,
                hits,
            });
        }
        self.hp_override = hp_override;
        logs
    }

    /// *Female Warrior* : le % de dégâts en plus de l'allié `actor` sur l'ennemi `foe`. Sabrina
    /// et les Chakram Dancers d'une équipe où une Sabrina vit, contre un ennemi sans effet
    /// bénéfique.
    pub(super) fn female_warrior_pct(&self, actor: usize, foe: usize) -> f64 {
        let me = &self.allies[actor].f;
        let from = has_skill(me, FEMALE_WARRIOR)
            || (family(me) == CHAKRAM_DANCER
                && self
                    .allies
                    .iter()
                    .any(|u| u.alive() && has_skill(&u.f, FEMALE_WARRIOR)));
        if from && !self.foes[foe].has_buff() {
            FEMALE_WARRIOR_PCT
        } else {
            0.0
        }
    }

    /// *Female Warrior* : le facteur des dégâts que Sabrina (`ally`) reçoit de l'ennemi `foe`.
    pub(super) fn female_warrior_guard(&self, ally: usize, foe: usize) -> f64 {
        if has_skill(&self.allies[ally].f, FEMALE_WARRIOR) && self.foes[foe].has_buff() {
            1.0 - FEMALE_WARRIOR_PCT / 100.0
        } else {
            1.0
        }
    }
}

/// Les groupes de `k` éléments de `items`, dans l'ordre.
fn combinations(items: &[usize], k: usize) -> Vec<Vec<usize>> {
    if k == 0 {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for (i, &first) in items.iter().enumerate() {
        for mut rest in combinations(&items[i + 1..], k - 1) {
            rest.insert(0, first);
            out.push(rest);
        }
    }
    out
}

/// Un skill passif ne fait pas attaquer d'allié (celui de Sabrina répète son S1 et son S2).
pub(super) fn played_ally_attack(skill: &Skill) -> Option<AllyAttack> {
    if passives::is_passive(skill) {
        None
    } else {
        ally_attack(skill)
    }
}
