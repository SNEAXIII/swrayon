//! Lecture de l'export SWEX. Seuls les champs utiles sont déclarés (jamais `session_key`).

use serde::Deserialize;

use crate::gear::{Artifact, RawArtifact, RawRelic, Relic};
use crate::stats::Stats;

/// Stat d'une rune, avec l'id d'effet de l'export comme discriminant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "u8")]
pub enum Stat {
    Hp = 1,
    HpPct = 2,
    Atk = 3,
    AtkPct = 4,
    Def = 5,
    DefPct = 6,
    Spd = 8,
    Cr = 9,
    Cd = 10,
    Res = 11,
    Acc = 12,
}

impl TryFrom<u8> for Stat {
    type Error = String;
    fn try_from(id: u8) -> Result<Self, String> {
        use Stat::*;
        Ok(match id {
            1 => Hp,
            2 => HpPct,
            3 => Atk,
            4 => AtkPct,
            5 => Def,
            6 => DefPct,
            8 => Spd,
            9 => Cr,
            10 => Cd,
            11 => Res,
            12 => Acc,
            _ => return Err(format!("unknown rune effect id: {id}")),
        })
    }
}

impl Stat {
    pub const ALL: [Stat; 11] = {
        use Stat::*;
        [Hp, HpPct, Atk, AtkPct, Def, DefPct, Spd, Cr, Cd, Res, Acc]
    };

    /// Nom dans le TOML et le rapport.
    pub fn name(self) -> &'static str {
        use Stat::*;
        match self {
            Hp => "HP",
            HpPct => "HP%",
            Atk => "ATK",
            AtkPct => "ATK%",
            Def => "DEF",
            DefPct => "DEF%",
            Spd => "SPD",
            Cr => "CR",
            Cd => "CD",
            Res => "RES",
            Acc => "ACC",
        }
    }

    pub fn from_name(name: &str) -> Option<Stat> {
        Stat::ALL.into_iter().find(|s| s.name() == name)
    }

    /// « ATK +14 % », « SPD +42 » : une valeur de rune comme en jeu, « % » pour les stats en
    /// pourcentage (CR, CD, RES et ACC comprises).
    pub fn value_text(self, value: f64) -> String {
        use Stat::*;
        let name = self.name().trim_end_matches('%');
        match self {
            Hp | Atk | Def | Spd => format!("{name} +{value}"),
            _ => format!("{name} +{value} %"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effect {
    pub stat: Stat,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sub {
    pub stat: Stat,
    /// Valeur meule comprise.
    pub value: f64,
    pub gem: bool,
    /// Part de `value` apportée par la meule.
    pub grind: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rune {
    pub id: u64,
    pub slot: u8,
    pub set_id: u8,
    pub stars: u8,
    pub upgrade: u8,
    pub main: Effect,
    pub innate: Option<Effect>,
    pub subs: Vec<Sub>,
    /// `unit_id` du monstre qui la porte.
    pub owner: Option<u64>,
    /// Rune antique (`class` brut au-dessus de 10) : rolls, gemmes et meules plus hauts.
    pub ancient: bool,
    /// Verrouillée en jeu (`rune_lock_list`).
    pub locked: bool,
    /// Rareté actuelle, 1 normale à 5 légendaire (`rank`).
    pub rarity: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Monster {
    pub unit_id: u64,
    pub master_id: u32,
    pub level: u8,
    pub stars: u8,
    pub element: u8,
    /// Stats de base (sans runes).
    pub base: Stats,
    /// Niveau de chaque skill : `(id com2us, niveau)`.
    pub skills: Vec<(u32, u8)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Account {
    pub monsters: Vec<Monster>,
    pub runes: Vec<Rune>,
    /// Les artefacts équipés et libres (intangibles compris : à l'appelant de les écarter).
    pub artifacts: Vec<Artifact>,
    pub relics: Vec<Relic>,
    /// Les bâtiments de gloire du compte (`deco_list`) ; `None` si l'export n'en a pas.
    pub buildings: Option<Buildings>,
    /// Avertissements de lecture (reliques de type inconnu).
    pub warnings: Vec<String>,
}

/// Les bâtiments de gloire qui donnent des stats en combat, par niveau. Identifiants de
/// `deco_list` : 4 Guardstone (DEF), 8 Crystal Altar (PV), 9 Ancient Sword (ATK), 15 à 19 les
/// Sanctuaires Feu, Eau, Vent, Lumière, Ténèbres (ATK de leur élément), 31 Fallen Ancient
/// Guardian (CD). Tous montent au niveau 20, qui donne l'ancien maximum du niveau 10 (Com2uS,
/// v6.2.7). Tables : wiki Fandom des bâtiments, reprises par RuneManager et jaswa
/// (`account-buildings.ts`, lu le 2026-12-16) ; SWARFARM donne les mêmes maxima.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Buildings {
    /// (identifiant, niveau) de chaque bâtiment de `deco_list`.
    pub levels: Vec<(u32, u8)>,
}

/// CD du Fallen Ancient Guardian par niveau (0 : pas construit).
const GUARDIAN_CD: [f64; 21] = [
    0.0, 1.0, 2.0, 3.0, 5.0, 6.0, 7.0, 9.0, 10.0, 11.0, 12.0, 13.0, 15.0, 16.0, 18.0, 19.0, 20.0,
    22.0, 23.0, 24.0, 25.0,
];

impl Buildings {
    /// Tous au maximum : le repli d'un export sans `deco_list`.
    pub fn max() -> Self {
        Buildings {
            levels: [4, 8, 9, 15, 16, 17, 18, 19, 31]
                .into_iter()
                .map(|id| (id, 20))
                .collect(),
        }
    }

    fn level(&self, id: u32) -> usize {
        self.levels
            .iter()
            .find(|(i, _)| *i == id)
            .map_or(0, |(_, l)| usize::from(*l).min(20))
    }

    /// % de la base : 1 par niveau.
    fn one_per_level(&self, id: u32) -> f64 {
        self.level(id) as f64
    }

    /// PV en % de la base (Crystal Altar).
    pub fn hp_pct(&self) -> f64 {
        self.one_per_level(8)
    }

    /// ATK en % de la base : Ancient Sword, plus le Sanctuaire de l'élément (nom SWARFARM : «
    /// Water »…), 1 par niveau et 21 au niveau 20.
    pub fn atk_pct(&self, element: &str) -> f64 {
        let sanctuary = match element {
            "Fire" => 15,
            "Water" => 16,
            "Wind" => 17,
            "Light" => 18,
            "Dark" => 19,
            _ => return self.one_per_level(9),
        };
        let level = self.level(sanctuary);
        let element_pct = if level == 20 { 21.0 } else { level as f64 };
        self.one_per_level(9) + element_pct
    }

    /// DEF en % de la base (Guardstone).
    pub fn def_pct(&self) -> f64 {
        self.one_per_level(4)
    }

    /// Points de CD (Fallen Ancient Guardian).
    pub fn cd_points(&self) -> f64 {
        GUARDIAN_CD[self.level(31)]
    }
}

#[derive(Deserialize)]
struct RawExport {
    unit_list: Vec<RawUnit>,
    runes: Vec<RawRune>,
    #[serde(default)]
    artifacts: Vec<RawArtifact>,
    #[serde(default)]
    relics: Vec<RawRelic>,
    #[serde(default)]
    rune_lock_list: Vec<RawLock>,
    #[serde(default)]
    deco_list: Option<Vec<RawDeco>>,
}

#[derive(Deserialize)]
struct RawDeco {
    master_id: u32,
    level: u8,
}

#[derive(Deserialize)]
struct RawLock {
    rune_id: u64,
}

#[derive(Deserialize)]
struct RawUnit {
    unit_id: i64,
    unit_master_id: u32,
    unit_level: u8,
    class: u8,
    attribute: u8,
    con: f64,
    atk: f64,
    def: f64,
    spd: f64,
    critical_rate: f64,
    critical_damage: f64,
    resist: f64,
    accuracy: f64,
    runes: Vec<RawRune>,
    #[serde(default)]
    skills: Vec<(u32, u8)>,
    #[serde(default)]
    artifacts: Vec<RawArtifact>,
    #[serde(default)]
    relics: Vec<RawRelic>,
}

#[derive(Deserialize)]
struct RawRune {
    rune_id: u64,
    occupied_type: u8,
    occupied_id: u64,
    slot_no: u8,
    #[serde(default)]
    rank: u8,
    class: u8,
    set_id: u8,
    upgrade_curr: u8,
    pri_eff: (Stat, f64),
    prefix_eff: (u8, f64),
    sec_eff: Vec<RawSub>,
}

/// `[stat, value, gem, grind]`; unpowered runes may omit gem and grind.
#[derive(Deserialize)]
struct RawSub(Stat, f64, #[serde(default)] u8, #[serde(default)] f64);

impl RawRune {
    fn into_rune(self) -> Result<Rune, String> {
        let innate = match self.prefix_eff {
            (0, _) => None,
            (id, value) => Some(Effect {
                stat: Stat::try_from(id)?,
                value,
            }),
        };
        Ok(Rune {
            id: self.rune_id,
            slot: self.slot_no,
            set_id: self.set_id,
            stars: self.class % 10,
            upgrade: self.upgrade_curr,
            main: Effect {
                stat: self.pri_eff.0,
                value: self.pri_eff.1,
            },
            innate,
            subs: self
                .sec_eff
                .into_iter()
                .map(|RawSub(stat, value, gem, grind)| Sub {
                    stat,
                    value: value + grind,
                    gem: gem != 0,
                    grind,
                })
                .collect(),
            owner: (self.occupied_type == 1).then_some(self.occupied_id),
            ancient: self.class > 10,
            locked: false,
            rarity: self.rank,
        })
    }
}

pub fn load(path: impl AsRef<std::path::Path>) -> Result<Account, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read the export {}: {e}", path.display()))?;
    let raw: RawExport = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid export {}: {e}", path.display()))?;

    let mut runes = Vec::new();
    let mut artifacts: Vec<Artifact> = Vec::new();
    let mut engraved: Vec<(u64, RawRelic)> = Vec::new();
    let mut monsters = Vec::with_capacity(raw.unit_list.len());
    for unit in raw.unit_list {
        // Placeholder units (e.g. temporary ones) come with unit_id -1.
        let Ok(unit_id) = u64::try_from(unit.unit_id) else {
            continue;
        };
        monsters.push(Monster {
            unit_id,
            master_id: unit.unit_master_id,
            level: unit.unit_level,
            stars: unit.class,
            element: unit.attribute,
            base: [
                unit.con * 15.0,
                unit.atk,
                unit.def,
                unit.spd,
                unit.critical_rate,
                unit.critical_damage,
                unit.resist,
                unit.accuracy,
            ],
            skills: unit.skills,
        });
        artifacts.extend(unit.artifacts.into_iter().map(RawArtifact::into_artifact));
        engraved.extend(unit.relics.into_iter().map(|r| (unit_id, r)));
        for rune in unit.runes {
            runes.push(rune.into_rune()?);
        }
    }
    for rune in raw.runes {
        runes.push(rune.into_rune()?);
    }
    for rune in &mut runes {
        rune.locked = raw.rune_lock_list.iter().any(|l| l.rune_id == rune.id);
    }
    artifacts.extend(raw.artifacts.into_iter().map(RawArtifact::into_artifact));

    // Une relique gravée est aussi dans `relics` (même `rid`) ; on la lit une fois et on note ses
    // porteurs.
    let mut warnings = Vec::new();
    let mut relics: Vec<Relic> = Vec::new();
    let mut add = |relic: RawRelic, owner: Option<u64>| match relic.into_relic() {
        Ok(relic) => {
            let at = relics.iter().position(|r| r.id == relic.id);
            let slot = match at {
                Some(i) => &mut relics[i],
                None => {
                    relics.push(relic);
                    relics.last_mut().expect("just pushed")
                }
            };
            if let Some(owner) = owner {
                slot.engraved.push(owner);
            }
        }
        Err(w) => {
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
    };
    for relic in raw.relics {
        add(relic, None);
    }
    for (owner, relic) in engraved {
        add(relic, Some(owner));
    }
    let buildings = raw.deco_list.map(|list| Buildings {
        levels: list.into_iter().map(|d| (d.master_id, d.level)).collect(),
    });
    Ok(Account {
        monsters,
        runes,
        artifacts,
        relics,
        buildings,
        warnings,
    })
}
