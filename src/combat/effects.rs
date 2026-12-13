//! Effets des skills joués : DEF↓, ATK↑, marque, ignore DEF et barre d'attaque ±, tous à 100 %
//! (les chances de la fiche ne se tirent pas). Les soins, boucliers, contrôles, purges et
//! résurrections sont ignorés sans bruit ; tout autre effet donne un avertissement.

use super::engine::Battle;
use super::plan::Target;
use crate::config;
use crate::skills::{Skill, SkillEffect};

/// Un effet durable que le moteur sait jouer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectKind {
    /// `Decrease DEF` : DEF −70 %.
    DefBreak,
    /// `Increase ATK` : ATK de combat +50 %.
    AtkUp,
    /// `Brand` : +25 % de dégâts reçus.
    Brand,
}

impl EffectKind {
    /// Le texte de la pastille.
    pub fn label(self) -> &'static str {
        match self {
            EffectKind::DefBreak => "DEF↓",
            EffectKind::AtkUp => "ATK↑",
            EffectKind::Brand => "Brand",
        }
    }

    /// Un debuff (posé sur les ennemis), par opposition à un buff (posé sur les alliés).
    pub fn harmful(self) -> bool {
        matches!(self, EffectKind::DefBreak | EffectKind::Brand)
    }
}

/// Un effet vu par l'affichage : sur qui, lequel, combien de tours restent.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveEffect {
    pub holder: Target,
    pub kind: EffectKind,
    pub turns: u32,
}

/// Un gain de barre d'attaque donné, en % de la barre (les baisses ne sont pas jouées).
#[derive(Debug, Clone, PartialEq)]
pub struct AtbChange {
    pub holder: Target,
    pub percent: u32,
}

/// Un effet posé sur un combattant.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Held {
    pub(super) kind: EffectKind,
    /// Tours restants du porteur.
    pub(super) turns: u32,
    /// Posé pendant son propre tour : ne baisse pas à la fin de ce tour-là.
    fresh: bool,
}

#[derive(Debug, Clone, Copy)]
enum Scope {
    /// Le lanceur.
    Own,
    /// Tous les vivants du camp concerné (alliés pour un buff, ennemis pour un debuff).
    Side,
    /// La cible du tour.
    Chosen,
}

#[derive(Debug, Clone, Copy)]
enum Change {
    Lasting(EffectKind, u32),
    /// Gain en % de la barre.
    Atb(u32),
}

/// Les effets d'un skill, lus avant les dégâts (ignore DEF les concerne) et posés après.
pub(super) struct EffectPlan {
    pub(super) ignore_def: bool,
    /// `Increase Damage` « To the enemy with half or less HP » : +% sur les coups du skill
    /// contre une cible à 50 % de PV ou moins (Talia S3).
    pub(super) low_hp_pct: f64,
    /// `Increase Damage` « Ally Attacker Application » : +% aux alliés qui attaquent avec le
    /// lanceur pendant ce skill (Talia S3).
    pub(super) coop_pct: f64,
    items: Vec<(Change, Scope)>,
    warnings: Vec<String>,
}

enum Class {
    Lasting(EffectKind),
    Atb,
    IgnoreDef,
    /// `Increase Damage` : sa note dit à qui (`EffectPlan::low_hp_pct`, `coop_pct`).
    DamageUp,
    Silent,
    Unhandled,
}

fn classify(name: &str) -> Class {
    match name {
        "Decrease DEF" => Class::Lasting(EffectKind::DefBreak),
        "Increase ATK" => Class::Lasting(EffectKind::AtkUp),
        "Brand" => Class::Lasting(EffectKind::Brand),
        "Ignore DEF" => Class::IgnoreDef,
        "Increase ATB" => Class::Atb,
        "Increase Damage" => Class::DamageUp,
        // Joué par `coop.rs`, après le skill.
        "Ally Attack" => Class::Silent,
        // Les baisses de barre ne sont pas jouées : ignorées sans bruit.
        "Decrease ATB" => Class::Silent,
        // Hors V1 : soins, boucliers, contrôles, purges, résurrections.
        "Heal"
        | "Self-Heal"
        | "Recovery"
        | "Shield"
        | "Stun"
        | "Freeze"
        | "Sleep"
        | "Provoke"
        | "Silence"
        | "Oblivion"
        | "Unrecoverable"
        | "Cleanse"
        | "Remove inability effect"
        | "Remove Buff"
        | "Revive" => Class::Silent,
        _ => Class::Unhandled,
    }
}

/// Ce qu'une note d'effet décide.
enum Note {
    /// L'effet s'applique.
    Applies,
    /// Condition connue qui ne tient pas.
    Skipped,
    /// Condition inconnue : avertissement, effet ignoré (pire cas).
    Unknown,
}

/// Note de position de coup (« 1st hit », « First 3 hits », « Only first hit »…) : informative.
fn is_hit_position(note: &str) -> bool {
    let words: Vec<&str> = note.split_whitespace().collect();
    let number = |w: &str| {
        let digits = w.trim_end_matches(|c: char| c.is_alphabetic());
        !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && matches!(&w[digits.len()..], "st" | "nd" | "rd" | "th")
    };
    match words[..] {
        ["first" | "last", "hit"] | ["first", "hit", "only"] => true,
        ["only", "first", "hit"] | ["one", "random", "per", "hit"] => true,
        ["first", n, "hits"] => n.bytes().all(|b| b.is_ascii_digit()),
        [n, "hit"] => number(n),
        [a, "and", b, "hit"] => number(a) && number(b),
        _ => false,
    }
}

/// Liste blanche des notes (insensible à la casse) :
/// - informatives, l'effet s'applique : positions de coup, « Guaranteed… », « After attacking »,
///   « 100% Chance if… » (les chances sont ignorées) ;
/// - évaluées : les deux conditions de PV pleins et « Elemental Advantage » (le lanceur a
///   l'avantage d'élément sur la cible) ;
/// - tout le reste est une condition inconnue.
fn note_holds(note: &str, full_hp: bool, advantage: bool) -> Note {
    let note = note.trim().trim_end_matches('.').to_lowercase();
    let verdict = |ok: bool| if ok { Note::Applies } else { Note::Skipped };
    match note.as_str() {
        "" => Note::Applies,
        "if at full hp" | "if your hp is full after the attack" => verdict(full_hp),
        "elemental advantage" => verdict(advantage),
        _ if is_hit_position(&note)
            || note.starts_with("guaranteed")
            || note.starts_with("after attacking")
            || note.starts_with("100% chance if") =>
        {
            Note::Applies
        }
        _ => Note::Unknown,
    }
}

/// Sur quel camp et quelles cibles porte l'effet.
fn scope(e: &SkillEffect) -> Scope {
    if e.self_effect {
        Scope::Own
    } else if e.aoe {
        Scope::Side
    } else {
        Scope::Chosen
    }
}

impl Battle<'_> {
    /// Lit les effets du skill joué par `actor` (allié ou ennemi).
    pub(super) fn plan_effects(&self, actor: Target, target: Target, skill: &Skill) -> EffectPlan {
        let who = &self.unit(actor).f;
        let advantage = config::element_beats(&who.element, &self.unit(target).f.element);
        let full_hp = who.hp >= who.max_hp;
        let mut plan = EffectPlan {
            ignore_def: false,
            low_hp_pct: 0.0,
            coop_pct: 0.0,
            items: Vec::new(),
            warnings: Vec::new(),
        };
        for e in skill.effects.iter().filter(|e| !e.on_death) {
            let class = classify(&e.name);
            if matches!(class, Class::Silent) {
                continue;
            }
            if matches!(class, Class::Unhandled) {
                plan.warnings.push(format!("unhandled effect: {}", e.name));
                continue;
            }
            let note = e.note.as_deref().unwrap_or("");
            if matches!(class, Class::DamageUp) {
                let pct = e.quantity.unwrap_or(0.0);
                match note.trim() {
                    "To the enemy with half or less HP" => plan.low_hp_pct += pct,
                    "Ally Attacker Application" => plan.coop_pct += pct,
                    other => plan.warnings.push(format!(
                        "unknown condition \"{other}\" on Increase Damage: effect not applied"
                    )),
                }
                continue;
            }
            match note_holds(note, full_hp, advantage) {
                Note::Applies => {}
                Note::Skipped => continue,
                Note::Unknown => {
                    plan.warnings.push(format!(
                        "unknown condition \"{}\" on {}: effect not applied",
                        note.trim(),
                        e.name
                    ));
                    continue;
                }
            }
            match class {
                Class::IgnoreDef => plan.ignore_def = true,
                Class::Lasting(kind) => {
                    let turns = e.quantity.map_or(1, |q| q.round().max(1.0) as u32);
                    plan.items.push((Change::Lasting(kind, turns), scope(e)));
                }
                Class::Atb => {
                    // `all` sans quantité (Resurge) : barre pleine ; sinon la quantité fait foi.
                    let quantity = e.quantity.map_or(0, |q| q.round().max(0.0) as u32);
                    let percent = if quantity > 0 || !e.all {
                        quantity
                    } else {
                        100
                    };
                    if percent != 0 {
                        plan.items.push((Change::Atb(percent), scope(e)));
                    }
                }
                Class::Silent | Class::Unhandled | Class::DamageUp => {}
            }
        }
        // Passif de Shaina : DEF↓ 1 tour sur chaque ennemi touché par une attaque.
        // ponytail: posé à la fin du skill comme les autres effets, et toujours réussi (pas de
        // jet ACC contre RES, comme tous les effets du simulateur ; `cap_acc` le rend sûr à 85 %).
        if matches!(actor, Target::Ally(_))
            && super::passives::breaks_def_on_attack(who)
            && !skill.multiplier_formula_raw.is_empty()
        {
            let scope = if skill.aoe {
                Scope::Side
            } else {
                Scope::Chosen
            };
            plan.items
                .push((Change::Lasting(EffectKind::DefBreak, 1), scope));
        }
        plan
    }

    fn unit(&self, t: Target) -> &super::engine::Unit {
        match t {
            Target::Ally(i) => &self.allies[i],
            Target::Enemy(i) => &self.foes[i],
        }
    }

    fn unit_mut(&mut self, t: Target) -> &mut super::engine::Unit {
        match t {
            Target::Ally(i) => &mut self.allies[i],
            Target::Enemy(i) => &mut self.foes[i],
        }
    }

    /// Les porteurs d'un effet : un buff va au camp du lanceur, un debuff au camp d'en face
    /// (ennemis pour un allié, alliés pour un ennemi).
    fn holders(
        &self,
        actor: Target,
        scope: Scope,
        (name, harmful): (&str, bool),
        chosen: Target,
        warnings: &mut Vec<String>,
    ) -> Vec<Target> {
        match scope {
            Scope::Own => vec![actor],
            Scope::Side => {
                let on_allies = matches!(actor, Target::Ally(_)) != harmful;
                if on_allies {
                    (0..self.allies.len())
                        .filter(|&i| self.allies[i].f.hp > 0)
                        .map(Target::Ally)
                        .collect()
                } else {
                    (0..self.foes.len())
                        .filter(|&i| self.foes[i].f.hp > 0)
                        .map(Target::Enemy)
                        .collect()
                }
            }
            Scope::Chosen => {
                let same_side = matches!(
                    (actor, chosen),
                    (Target::Ally(_), Target::Ally(_)) | (Target::Enemy(_), Target::Enemy(_))
                );
                let right_side = same_side != harmful;
                let alive = match chosen {
                    Target::Ally(i) => self.allies[i].f.hp > 0,
                    Target::Enemy(i) => self.foes[i].f.hp > 0,
                };
                if !right_side {
                    let side = if harmful == matches!(actor, Target::Ally(_)) {
                        "an enemy"
                    } else {
                        "an ally"
                    };
                    warnings.push(format!("{name}: no valid holder (targets {side})"));
                    Vec::new()
                } else if alive {
                    vec![chosen]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Pose les effets lus : renvoie ceux qui durent, les changements de barre et les
    /// avertissements.
    pub(super) fn apply_effects(
        &mut self,
        actor: Target,
        chosen: Target,
        plan: EffectPlan,
    ) -> (Vec<ActiveEffect>, Vec<AtbChange>, Vec<String>) {
        let (mut applied, mut atb) = (Vec::new(), Vec::new());
        let mut warnings = plan.warnings;
        for (change, scope) in plan.items {
            match change {
                Change::Lasting(kind, turns) => {
                    let label = (kind.label(), kind.harmful());
                    for holder in self.holders(actor, scope, label, chosen, &mut warnings) {
                        let own_turn = holder == actor;
                        let unit = self.unit_mut(holder);
                        let kept = match unit.effects.iter_mut().find(|h| h.kind == kind) {
                            // Pas de cumul : la durée la plus longue reste.
                            Some(h) if h.turns >= turns => h.turns,
                            Some(h) => {
                                h.turns = turns;
                                h.fresh = own_turn;
                                turns
                            }
                            None => {
                                unit.effects.push(Held {
                                    kind,
                                    turns,
                                    fresh: own_turn,
                                });
                                turns
                            }
                        };
                        applied.push(ActiveEffect {
                            holder,
                            kind,
                            turns: kept,
                        });
                    }
                }
                Change::Atb(percent) => {
                    let label = ("Increase ATB", false);
                    for holder in self.holders(actor, scope, label, chosen, &mut warnings) {
                        self.unit_mut(holder).atb += u64::from(percent) * 100;
                        atb.push(AtbChange { holder, percent });
                    }
                }
            }
        }
        (applied, atb, warnings)
    }

    /// Fin du tour de `who` : ses effets perdent un tour, sauf ceux qu'il vient de se poser.
    pub(super) fn end_turn(&mut self, who: Target) {
        let unit = self.unit_mut(who);
        for h in &mut unit.effects {
            if h.fresh {
                h.fresh = false;
            } else {
                h.turns = h.turns.saturating_sub(1);
            }
        }
        unit.effects.retain(|h| h.turns > 0);
    }

    /// Tous les effets actifs, alliés puis ennemis.
    pub(super) fn active_effects(&self) -> Vec<ActiveEffect> {
        let side = |units: &[super::engine::Unit], target: fn(usize) -> Target| {
            units
                .iter()
                .enumerate()
                .flat_map(|(i, u)| {
                    u.effects.iter().map(move |h| ActiveEffect {
                        holder: target(i),
                        kind: h.kind,
                        turns: h.turns,
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut all = side(self.allies, Target::Ally);
        all.extend(side(&self.foes, Target::Enemy));
        all
    }
}
