//! Stats dérivées d'un monstre : `DMG` (dégâts d'un skill, formule de `damage::hit`), `EHP` et
//! `EHP_D` (défense cassée) ; la DEF passe par `damage::def_factor`. Voir docs/ehp-degats.md.

use crate::config::element_name;
use crate::damage::{self, Crit, HitInput, def_factor};
use crate::export::Monster;
use crate::gear::{DmgMods, GearEffects, RelicBonus};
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
    /// PV des cibles en % de leurs PV max pour tous les coups (`target_hp = "low"`) ; `None` :
    /// PV pleins. Optimiseur seulement : le simulateur suit les vrais PV.
    pub target_low_hp: Option<f64>,
    /// Valeurs sans runes (base et artefacts), pour la conversion en rolls : voir `set_without`.
    pub without: [f64; 3],
    /// RES max des ennemis du donjon avec `cap_acc` : le rapport affiche l'ACC capée. Hors
    /// recherche.
    pub boss_res: Option<f64>,
    /// Précision donnée par un passif de l'équipe (`config::PRECISION_ACC`), déjà retirée du
    /// minimum `cap_acc` ; le rapport l'ajoute à la fiche. Hors recherche.
    pub acc_passive: f64,
    /// L'équipement du build évalué : ses mains sont dans la fiche (`GearEffects::apply`), ses
    /// effets sur les dégâts et la relique comptés par `values`. `config::resolve` y met
    /// l'équipement en place, une `Assignment` celui de son build ; la recherche l'ignore (elle
    /// choisit le sien et passe par `values_with`).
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
            target_low_hp: None,
            without: [0.0; 3],
            boss_res: None,
            acc_passive: 0.0,
            gear: GearEffects::default(),
        }
    }
}

/// Les stats lues par une relique (index de `Sheet`) : PV, ATK et DEF de combat sans buffs (fiche
/// + base × `combat_pct`), et la vitesse de combat ; les autres à 0.
pub fn relic_read(base: &Stats, combat_pct: &[f64; 3], sheet: &Stats, combat_speed: f64) -> Stats {
    let mut read = [0.0; 8];
    for (k, f) in [Sheet::Hp, Sheet::Atk, Sheet::Def].into_iter().enumerate() {
        read[f] = sheet[f] + base[f] * combat_pct[k] / 100.0;
    }
    read[Sheet::Spd] = combat_speed;
    read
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
        let relic = self.gear.relic;
        let bonus = |read: &Stats| relic.map_or(RelicBonus::default(), |r| r.bonus(read));
        self.combat_stats_with(m, sheet, combat_speed, &bonus)
    }

    /// `combat_stats` avec la propriété de relique `relic`, fonction des stats lues
    /// (`relic_read`) : la recherche y passe une relique choisie, ou un majorant.
    pub fn combat_stats_with(
        &self,
        m: &Monster,
        sheet: &Stats,
        combat_speed: f64,
        relic: &dyn Fn(&Stats) -> RelicBonus,
    ) -> CombatStats {
        let read = relic_read(&m.base, &self.combat_pct, sheet, combat_speed);
        let relic = relic(&read);
        let plus = |f: Sheet, pct: f64| m.base[f] * pct / 100.0;
        CombatStats {
            hp: read[Sheet::Hp] + plus(Sheet::Hp, relic.hp_pct),
            atk: read[Sheet::Atk] + plus(Sheet::Atk, relic.atk_pct),
            def: read[Sheet::Def] + plus(Sheet::Def, relic.def_pct),
            relic,
        }
    }

    /// `DMG` : Σ des uses, de leurs lancers, de `damage::hit` sur chaque cible. `stats` : PV, ATK
    /// (Hausse ATK comprise) et DEF de combat. Cibles à PV pleins (222 compte en entier, 223 pas
    /// du tout) ; lanceur à `low_hp` s'il y en a un. Croît avec chaque champ de `mods` qu'il lit
    /// (CD par slot, 224, 222, dégâts en plus, élément) : la recherche en tire ses bornes.
    fn damage(
        &self,
        m: &Monster,
        sheet: &Stats,
        (hp, atk, def): (f64, f64, f64),
        speed: f64,
        relic_dmg_pct: f64,
        mods: &DmgMods,
    ) -> f64 {
        // ponytail: cibles et lanceur à PV pleins ou à `low_hp` %, les mêmes pour tous les coups
        // (les PV de la cible ne baissent pas d'un coup à l'autre).
        let attacker = element_name(m.element);
        let rate = self.low_hp.map_or(1.0, |p| (p / 100.0).clamp(0.0, 1.0));
        let target_rate = self
            .target_low_hp
            .map_or(1.0, |p| (p / 100.0).clamp(0.0, 1.0));
        // ponytail: ATK lue après Hausse ATK (×1,5), hypothèse non vérifiée.
        let additional = mods.additional_per_hit(hp, atk, def, speed);
        let mut vars = Vars {
            atk,
            hp,
            def,
            spd: speed,
            level: f64::from(m.level),
            attack_cur_hp_rate: rate,
            attack_cur_hp: hp * rate,
            attack_loss_hp: hp * (1.0 - rate),
            target_cur_hp_rate: target_rate,
            ..Vars::default()
        };
        let base_cd = sheet[Sheet::Cd]
            + self.cd_points
            + mods.high_hp_cd * target_rate
            + mods.low_hp_cd * (1.0 - target_rate);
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
                vars.target_cur_hp = foe.hp * target_rate;
                vars.target_def = foe.def;
                vars.target_spd = foe.spd;
                let hit = |hits: u32, cd: f64| {
                    damage::hit(&HitInput {
                        formula: s.formula.eval(&vars),
                        skillups: s.bonus,
                        hits,
                        crit: self.crit(attacker, sheet[Sheet::Cr], &foe.element),
                        crit_dmg: cd / 100.0,
                        dmg_pct: (mods.dmg_vs(Some(&foe.element)) + relic_dmg_pct) / 100.0,
                        target_def: foe.def,
                        variance: 1.0,
                        additional,
                    })
                };
                // Le CD de première attaque (411) sur le seul 1er coup, sur chaque cible comme le
                // simulateur.
                per_cast += hit(s.hits.saturating_sub(1), cd) + hit(1, cd + mods.first_hit_cd);
            }
            total += f64::from(u.casts) * per_cast;
        }
        total
    }

    /// `[DMG, EHP, EHP_D]` pour une fiche (mains d'équipement comprises) et une vitesse de combat.
    pub fn values(&self, m: &Monster, sheet: &Stats, combat_speed: f64) -> [f64; 3] {
        let relic = self.gear.relic;
        let bonus = |read: &Stats| relic.map_or(RelicBonus::default(), |r| r.bonus(read));
        self.values_with(m, sheet, combat_speed, &self.gear.mods, &bonus)
    }

    /// `values` avec ces effets d'artefacts et cette propriété de relique (voir
    /// `combat_stats_with`) au lieu de `gear`. Croît avec chaque champ de `mods` et de la
    /// propriété.
    pub fn values_with(
        &self,
        m: &Monster,
        sheet: &Stats,
        combat_speed: f64,
        mods: &DmgMods,
        relic: &dyn Fn(&Stats) -> RelicBonus,
    ) -> [f64; 3] {
        let CombatStats {
            hp,
            atk,
            def,
            relic,
        } = self.combat_stats_with(m, sheet, combat_speed, relic);
        // ponytail: ×1,5 sans l'effet du buff ATK (204, 226), que seul le simulateur joue.
        let atk = atk * if self.atk_buff { 1.5 } else { 1.0 };
        let dmg = self.damage(m, sheet, (hp, atk, def), combat_speed, relic.dmg_pct, mods);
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
