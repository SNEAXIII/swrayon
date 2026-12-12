//! Stats dérivées d'un monstre : `DMG` (dégâts d'un skill, formule de `damage::hit`), `EHP` et
//! `EHP_D` (défense cassée) ; la DEF passe par `damage::def_factor`. Voir docs/ehp-degats.md.

use crate::config::element_name;
use crate::damage::{self, Crit, HitInput, def_factor};
use crate::export::Monster;
use crate::gear::{GearEffects, RelicBonus};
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
    /// Slot du skill (1 à 4), pour le CD d'artefact par slot ; 0 si SWARFARM n'en donne pas.
    pub slot: u8,
    /// Le skill touche tous les ennemis : pas de CD cible unique.
    pub aoe: bool,
}

impl DamageSkill {
    /// `skill` compté au niveau max ; le niveau lu dans `m.skills` (1 si absent) n'est qu'affiché.
    pub fn new(skill: &Skill, m: &Monster) -> Result<Self, String> {
        let level = m
            .skills
            .iter()
            .find(|(id, _)| *id == skill.com2us_id)
            .map_or(1, |&(_, level)| level);
        // Les formules sur les PV actuels sont acceptées : `values` les lit à PV pleins.
        let formula = skill.formula()?;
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
            slot: u8::try_from(skill.slot).unwrap_or(0),
            aoe: skill.aoe,
        })
    }
}

/// Une cible d'un skill : un ennemi de l'étage, ou la cible écrite de l'équipe.
#[derive(Debug, Clone, PartialEq)]
pub struct Foe {
    pub hp: f64,
    pub def: f64,
    /// Nom SWARFARM (« Fire »…) ; vide : neutre.
    pub element: String,
    pub spd: f64,
}

impl Foe {
    /// La cible quand rien ne la donne : DEF de SWOP, PV inconnus (0), neutre.
    pub fn unknown() -> Self {
        Foe {
            hp: 0.0,
            def: DEFAULT_TARGET_DEF,
            element: String::new(),
            spd: 0.0,
        }
    }
}

/// Un skill lancé `casts` fois contre les mêmes cibles (toutes si `skill.aoe`).
#[derive(Debug, Clone, PartialEq)]
pub struct DamageUse {
    pub skill: DamageSkill,
    pub casts: u32,
    pub foes: Vec<Foe>,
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
    /// `DMG` toujours en coup critique (`Crit::Always`).
    pub assume_crit: bool,
    /// Membre d'une équipe de donjon : un coup est critique seulement si CR de fiche + `lead_cr`
    /// et avantage d'élément contre la cible ≥ 100 (ou `assume_crit`), sinon non
    /// critique. Hors équipe de donjon : la moyenne `1 + CR × CD`, CR plafonné à 100 %.
    pub crit_capped: bool,
    /// CR reçu du lead, en points.
    pub lead_cr: f64,
    /// Les skills de `DMG` et leurs cibles : ceux des tours du monstre dans les `[[team.wave]]`,
    /// sinon son `skill` contre le boss, la `target` de l'équipe ou une cible inconnue. Vide :
    /// `DMG` vaut 0, son minimum et son poids sont ignorés.
    pub uses: Vec<DamageUse>,
    /// PV du lanceur en % de ses PV max (`hp = "low"`) ; `None` : PV pleins. Lu par les formules
    /// sur ses PV actuels.
    pub low_hp: Option<f64>,
    /// Valeurs sans runes (base et artefacts), pour la conversion en rolls : voir `set_without`.
    pub without: [f64; 3],
    /// RES max des ennemis du donjon avec `cap_acc` : le rapport affiche l'ACC capée. Hors
    /// recherche.
    pub boss_res: Option<f64>,
    /// L'équipement du monstre : ses mains sont dans la fiche (`GearEffects::apply`), ses effets
    /// sur les dégâts et la relique comptés par `values`.
    pub gear: GearEffects,
}

/// Les stats de combat sans buffs d'un monstre : fiche + base × `combat_pct`, plus le bonus de
/// relique.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombatStats {
    pub hp: f64,
    pub atk: f64,
    pub def: f64,
    pub relic: RelicBonus,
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
            crit_capped: false,
            lead_cr: 0.0,
            uses: Vec::new(),
            low_hp: None,
            without: [0.0; 3],
            boss_res: None,
            gear: GearEffects::default(),
        }
    }
}

/// PV / `def_factor(DEF)` : les PV divisés par la part des dégâts encaissés.
fn ehp(hp: f64, def: f64) -> f64 {
    hp / def_factor(def)
}

impl DerivedCriteria {
    /// Aucun minimum ni poids (ceux de `DMG` ne comptent pas sans skill).
    pub fn is_empty(&self) -> bool {
        !Derived::ALL.into_iter().any(|d| self.used(d))
    }

    /// `d` a un minimum ou un poids (`DMG` seulement avec un skill).
    pub fn used(&self, d: Derived) -> bool {
        let i = d as usize;
        (d != Derived::Dmg || !self.uses.is_empty())
            && (self.min[i].is_some() || self.weights[i] != 0.0)
    }

    /// « S3 Dark Force lv 3/4 » pour un seul lancer, « S1 ×3, S3 ×1 » sinon (lancers par slot) ;
    /// `None` sans skill.
    pub fn uses_label(&self) -> Option<String> {
        if let [u] = &self.uses[..]
            && u.casts == 1
        {
            return Some(u.skill.name.clone());
        }
        let mut slots: Vec<(u8, u32)> = Vec::new();
        for u in &self.uses {
            match slots.iter_mut().find(|(s, _)| *s == u.skill.slot) {
                Some((_, casts)) => *casts += u.casts,
                None => slots.push((u.skill.slot, u.casts)),
            }
        }
        (!slots.is_empty()).then(|| {
            slots
                .iter()
                .map(|(s, n)| format!("S{s} ×{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        })
    }

    /// Le crit d'un coup de `attacker` (nom SWARFARM de son élément) à `sheet_cr` de CR de fiche,
    /// contre une cible d'élément `foe`.
    fn crit(&self, attacker: &str, sheet_cr: f64, foe: &str) -> Crit {
        if self.assume_crit {
            return Crit::Always;
        }
        if !self.crit_capped {
            return Crit::Expected((sheet_cr / 100.0).clamp(0.0, 1.0));
        }
        let element = damage::element_cr(attacker, foe);
        if sheet_cr + self.lead_cr + element >= 100.0 {
            Crit::Always
        } else {
            Crit::Never
        }
    }

    /// PV, ATK et DEF de combat sans buffs : fiche + base × `combat_pct`, plus la propriété unique
    /// de la relique, lue sur les stats de combat sans elle (pas de cercle : une relique ne lit
    /// jamais la stat qu'elle donne).
    pub fn combat_stats(&self, m: &Monster, sheet: &Stats, combat_speed: f64) -> CombatStats {
        let combat = |f: Sheet, pct: f64| sheet[f] + m.base[f] * pct / 100.0;
        let (hp, atk, def) = (
            combat(Sheet::Hp, self.combat_pct[0]),
            combat(Sheet::Atk, self.combat_pct[1]),
            combat(Sheet::Def, self.combat_pct[2]),
        );
        let mut read = [0.0; 8];
        read[Sheet::Hp] = hp;
        read[Sheet::Atk] = atk;
        read[Sheet::Def] = def;
        read[Sheet::Spd] = combat_speed;
        let relic = self
            .gear
            .relic
            .map_or(RelicBonus::default(), |r| r.bonus(&read));
        let plus = |f: Sheet, pct: f64| m.base[f] * pct / 100.0;
        CombatStats {
            hp: hp + plus(Sheet::Hp, relic.hp_pct),
            atk: atk + plus(Sheet::Atk, relic.atk_pct),
            def: def + plus(Sheet::Def, relic.def_pct),
            relic,
        }
    }

    /// `DMG` : Σ des uses, de leurs lancers, de `damage::hit` sur chaque cible. `stats` : PV, ATK
    /// (Hausse ATK comprise) et DEF de combat. Cibles à PV pleins (222 compte en entier, 223 pas
    /// du tout) ; lanceur à `low_hp` s'il y en a un.
    fn damage(
        &self,
        m: &Monster,
        sheet: &Stats,
        (hp, atk, def): (f64, f64, f64),
        speed: f64,
        relic_dmg_pct: f64,
    ) -> f64 {
        // ponytail: cibles à PV pleins, lanceur à PV pleins ou `low_hp`, jamais entre les deux.
        let mods = &self.gear.mods;
        let attacker = element_name(m.element);
        let rate = self.low_hp.map_or(1.0, |p| (p / 100.0).clamp(0.0, 1.0));
        // ponytail: ATK lue après Hausse ATK (×1,5), hypothèse non vérifiée.
        let additional = mods.additional_per_hit(hp, atk, def, speed);
        let mut vars = Vars {
            atk,
            hp,
            def,
            spd: speed,
            level: f64::from(m.level),
            target_cur_hp_rate: 1.0,
            attack_cur_hp_rate: rate,
            attack_cur_hp: hp * rate,
            attack_loss_hp: hp * (1.0 - rate),
            ..Vars::default()
        };
        let base_cd = sheet[Sheet::Cd] + self.cd_points + mods.high_hp_cd;
        let mut total = 0.0;
        for u in &self.uses {
            let s = &u.skill;
            let mut cd = base_cd;
            if let Some(i) = usize::from(s.slot).checked_sub(1).filter(|&i| i < 4) {
                cd += mods.skill_cd[i];
            }
            if !s.aoe {
                cd += mods.single_cd;
            }
            let mut per_cast = 0.0;
            for foe in &u.foes {
                vars.target_hp = foe.hp;
                vars.target_cur_hp = foe.hp;
                vars.target_def = foe.def;
                vars.target_spd = foe.spd;
                per_cast += damage::hit(&HitInput {
                    formula: s.formula.eval(&vars),
                    skillups: s.bonus,
                    hits: s.hits,
                    crit: self.crit(attacker, sheet[Sheet::Cr], &foe.element),
                    crit_dmg: cd / 100.0,
                    dmg_pct: (mods.dmg_vs(Some(&foe.element)) + relic_dmg_pct) / 100.0,
                    target_def: foe.def,
                    variance: 1.0,
                    additional,
                });
            }
            total += f64::from(u.casts) * per_cast;
        }
        total
    }

    /// `[DMG, EHP, EHP_D]` pour une fiche (mains d'équipement comprises) et une vitesse de combat.
    pub fn values(&self, m: &Monster, sheet: &Stats, combat_speed: f64) -> [f64; 3] {
        let CombatStats {
            hp,
            atk,
            def,
            relic,
        } = self.combat_stats(m, sheet, combat_speed);
        let atk = atk * if self.atk_buff { 1.5 } else { 1.0 };
        let dmg = self.damage(m, sheet, (hp, atk, def), combat_speed, relic.dmg_pct);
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
    /// changement de `combat_pct`, `cd_points`, `uses` ou de leurs cibles : sinon les rolls sont
    /// faux.
    pub fn set_without(&mut self, m: &Monster, spd_bonus_pct: f64) {
        let sheet = self.gear.apply(stats::sheet_stats(m, &[], None));
        self.without = self.values(m, &sheet, stats::combat_speed(m, &sheet, spd_bonus_pct));
    }
}
