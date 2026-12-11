//! Stats dérivées d'un monstre : `DMG` (dégâts d'un skill en coup critique), `EHP` et `EHP_D`
//! (défense cassée). Voir docs/ehp-degats.md.

use crate::export::Monster;
use crate::skills::{Formula, Skill, Vars};
use crate::stats::{self, Sheet, Stats};

/// Stat dérivée, index dans les `[_; 3]` de `DerivedCriteria`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Derived {
    Dmg,
    Ehp,
    EhpD,
}

impl Derived {
    pub const ALL: [Derived; 3] = [Derived::Dmg, Derived::Ehp, Derived::EhpD];

    /// Nom dans le TOML et le rapport.
    pub fn name(self) -> &'static str {
        ["DMG", "EHP", "EHP_D"][self as usize]
    }

    pub fn from_name(name: &str) -> Option<Derived> {
        Derived::ALL.into_iter().find(|d| d.name() == name)
    }
}

/// DEF de la cible quand elle n'est pas connue, comme SWOP.
pub const DEFAULT_TARGET_DEF: f64 = 800.0;

/// Le skill de dégâts d'un monstre, compté au niveau max.
#[derive(Debug, Clone, PartialEq)]
pub struct DamageSkill {
    /// « S3 Dark Force lv 3/4 », pour le rapport.
    pub name: String,
    pub formula: Formula,
    /// Σ des montées « Damage », en fraction (0,2 pour +20 %).
    pub bonus: f64,
    /// Nombre de coups, au moins 1.
    pub hits: u32,
}

impl DamageSkill {
    /// `skill` compté au niveau max ; le niveau lu dans `m.skills` (1 si absent) n'est qu'affiché.
    pub fn new(skill: &Skill, m: &Monster) -> Result<Self, String> {
        let level = m
            .skills
            .iter()
            .find(|(id, _)| *id == skill.com2us_id)
            .map_or(1, |&(_, level)| level);
        let formula = skill.formula()?;
        if formula.uses_combat_vars() {
            return Err("unsupported formula: current HP variable (combat only)".into());
        }
        Ok(DamageSkill {
            name: format!(
                "S{} {} lv {level}/{}",
                skill.slot,
                skill.name,
                skill.max_level()
            ),
            formula,
            bonus: skill.damage_bonus(skill.max_level()),
            hits: skill.hits(),
        })
    }
}

/// Critères d'un monstre sur ses stats dérivées.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedCriteria {
    pub min: [Option<f64>; 3],
    pub weights: [f64; 3],
    /// % de la stat de base ajoutés à la fiche pour PV, ATK et DEF (tours, guilde, lead).
    pub combat_pct: [f64; 3],
    /// Points de CD ajoutés à la fiche (tours, lead).
    pub cd_points: f64,
    /// `EHP` et `EHP_D` avec `combat_pct` ; sinon sur la fiche, comme SWOP.
    pub ehp_combat: bool,
    /// Buff « Hausse ATK » : +50 % de l'ATK totale de combat (runes, tours et lead compris).
    pub atk_buff: bool,
    /// `DMG` toujours en coup critique, × (1 + CD) ; sinon la moyenne × (1 + CR × CD), CR plafonné
    /// à 100 %.
    pub assume_crit: bool,
    /// `None` : `DMG` vaut 0, son minimum et son poids sont ignorés.
    pub skill: Option<DamageSkill>,
    pub target_hp: f64,
    pub target_def: f64,
    pub target_spd: f64,
    /// Valeurs sans runes (base et artefacts), pour la conversion en rolls : voir `set_without`.
    pub without: [f64; 3],
    /// RES max des ennemis du donjon avec `cap_acc` : le rapport affiche l'ACC capée. Hors
    /// recherche.
    pub boss_res: Option<f64>,
}

impl Default for DerivedCriteria {
    fn default() -> Self {
        DerivedCriteria {
            min: [None; 3],
            weights: [0.0; 3],
            combat_pct: [0.0; 3],
            cd_points: 0.0,
            ehp_combat: false,
            atk_buff: false,
            assume_crit: false,
            skill: None,
            target_hp: 0.0,
            target_def: DEFAULT_TARGET_DEF,
            target_spd: 0.0,
            without: [0.0; 3],
            boss_res: None,
        }
    }
}

/// PV × (1140 + 3,5 × DEF) / 1000 : les PV divisés par la part des dégâts encaissés.
fn ehp(hp: f64, def: f64) -> f64 {
    hp * (1140.0 + 3.5 * def) / 1000.0
}

impl DerivedCriteria {
    /// Aucun minimum ni poids (ceux de `DMG` ne comptent pas sans skill).
    pub fn is_empty(&self) -> bool {
        !Derived::ALL.into_iter().any(|d| self.used(d))
    }

    /// `d` a un minimum ou un poids (`DMG` seulement avec un skill).
    pub fn used(&self, d: Derived) -> bool {
        let i = d as usize;
        (d != Derived::Dmg || self.skill.is_some())
            && (self.min[i].is_some() || self.weights[i] != 0.0)
    }

    /// `[DMG, EHP, EHP_D]` pour une fiche et une vitesse de combat.
    pub fn values(&self, m: &Monster, sheet: &Stats, combat_speed: f64) -> [f64; 3] {
        let combat = |f: Sheet, pct: f64| sheet[f] + m.base[f] * pct / 100.0;
        let hp = combat(Sheet::Hp, self.combat_pct[0]);
        let atk = combat(Sheet::Atk, self.combat_pct[1]) * if self.atk_buff { 1.5 } else { 1.0 };
        let def = combat(Sheet::Def, self.combat_pct[2]);
        let dmg = self.skill.as_ref().map_or(0.0, |s| {
            let vars = Vars {
                atk,
                hp,
                def,
                spd: combat_speed,
                level: f64::from(m.level),
                target_hp: self.target_hp,
                target_def: self.target_def,
                target_spd: self.target_spd,
                ..Vars::default()
            };
            let cd = (sheet[Sheet::Cd] + self.cd_points) / 100.0;
            // ponytail: CR de fiche seul (ni lead ni avantage d'élément), comme cap_crit sans donjon.
            let cr = if self.assume_crit {
                1.0
            } else {
                (sheet[Sheet::Cr] / 100.0).clamp(0.0, 1.0)
            };
            let crit = 1.0 + cr * cd;
            s.formula.eval(&vars) * (1.0 + s.bonus) * f64::from(s.hits) * crit * 1000.0
                / (1140.0 + 3.5 * self.target_def)
        });
        let (hp, def) = if self.ehp_combat {
            (hp, def)
        } else {
            (sheet[Sheet::Hp], sheet[Sheet::Def])
        };
        [dmg, ehp(hp, def), ehp(hp, def * 0.3)]
    }

    /// Σ poids × rolls, 1 roll = +8 % de la valeur sans runes ; une stat sans valeur sans runes
    /// (`DMG` sans skill) compte zéro. `values` vient de [`Self::values`], calculé une fois pour
    /// les minimums et le score.
    pub fn score(&self, values: &[f64; 3]) -> f64 {
        (0..3)
            .filter(|&i| self.without[i] > 0.0)
            .map(|i| self.weights[i] * (values[i] - self.without[i]) / (0.08 * self.without[i]))
            .sum()
    }

    /// Remplit `without` : base seule, à la vitesse de combat sans runes (`spd_bonus_pct` =
    /// bonus du compte plus lead, comme `BuildCriteria::spd_bonus_pct`). À rappeler après tout
    /// changement de `combat_pct`, `cd_points`, `skill` ou de la cible : sinon les rolls sont faux.
    pub fn set_without(&mut self, m: &Monster, spd_bonus_pct: f64) {
        let sheet = stats::sheet_stats(m, &[], None);
        self.without = self.values(m, &sheet, stats::combat_speed(m, &sheet, spd_bonus_pct));
    }
}
