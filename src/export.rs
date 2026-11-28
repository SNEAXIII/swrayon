//! Lecture de l'export SWEX. Seuls les champs utiles sont déclarés (jamais `session_key`).

use serde::Deserialize;

use crate::stats::{Sheet, Stats};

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
            _ => return Err(format!("id d'effet de rune inconnu : {id}")),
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct Monster {
    pub unit_id: u64,
    pub master_id: u32,
    pub level: u8,
    pub stars: u8,
    pub element: u8,
    /// Stats de base (sans runes ni artefacts).
    pub base: Stats,
    /// Stats fixes des artefacts équipés (main stat uniquement) : PV, ATK et DEF seulement.
    pub artifact: Stats,
    /// Niveau de chaque skill : `(id com2us, niveau)`.
    pub skills: Vec<(u32, u8)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub monsters: Vec<Monster>,
    pub runes: Vec<Rune>,
}

#[derive(Deserialize)]
struct RawExport {
    unit_list: Vec<RawUnit>,
    runes: Vec<RawRune>,
}

#[derive(Deserialize)]
struct RawUnit {
    unit_id: u64,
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
    artifacts: Vec<RawArtifact>,
    #[serde(default)]
    skills: Vec<(u32, u8)>,
}

#[derive(Deserialize)]
struct RawArtifact {
    pri_effect: Vec<i64>,
}

#[derive(Deserialize)]
struct RawRune {
    rune_id: u64,
    occupied_type: u8,
    occupied_id: u64,
    slot_no: u8,
    class: u8,
    set_id: u8,
    upgrade_curr: u8,
    pri_eff: (Stat, f64),
    prefix_eff: (u8, f64),
    sec_eff: Vec<(Stat, f64, u8, f64)>,
}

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
                .map(|(stat, value, gem, grind)| Sub {
                    stat,
                    value: value + grind,
                    gem: gem != 0,
                    grind,
                })
                .collect(),
            owner: (self.occupied_type == 1).then_some(self.occupied_id),
        })
    }
}

pub fn load(path: impl AsRef<std::path::Path>) -> Result<Account, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Impossible de lire l'export {} : {e}", path.display()))?;
    let raw: RawExport = serde_json::from_str(&text)
        .map_err(|e| format!("Export {} invalide : {e}", path.display()))?;

    let mut runes = Vec::new();
    let mut monsters = Vec::with_capacity(raw.unit_list.len());
    for unit in raw.unit_list {
        let mut artifact = [0.0; 8];
        for a in &unit.artifacts {
            match a.pri_effect[..] {
                [100, v, ..] => artifact[Sheet::Hp] += v as f64,
                [101, v, ..] => artifact[Sheet::Atk] += v as f64,
                [102, v, ..] => artifact[Sheet::Def] += v as f64,
                _ => {}
            }
        }
        monsters.push(Monster {
            unit_id: unit.unit_id,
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
            artifact,
            skills: unit.skills,
        });
        for rune in unit.runes {
            runes.push(rune.into_rune()?);
        }
    }
    for rune in raw.runes {
        runes.push(rune.into_rune()?);
    }
    Ok(Account { monsters, runes })
}
