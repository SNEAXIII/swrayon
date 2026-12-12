//! Artefacts et reliques de l'export, et les tables qui s'y rattachent (voir
//! `docs/artefacts-reliques.md`).

use serde::Deserialize;

use crate::export::Stat;

/// Un artefact (slot 1 : élément, slot 2 : archétype).
#[derive(Debug, Clone, PartialEq)]
pub struct Artifact {
    pub id: u64,
    /// 1 élément, 2 archétype (`type` de l'export).
    pub slot: u8,
    /// Id d'élément de l'export (1 Eau, 2 Feu, 3 Vent, 4 Lumière, 5 Ténèbres) ; 0 pour un
    /// artefact d'archétype.
    pub element: u8,
    /// 1 attaque, 2 défense, 3 PV, 4 support (`unit_style`) ; 0 pour un artefact d'élément.
    pub archetype: u8,
    /// Intangible : jamais proposé (décision du 2026-12-12).
    pub intangible: bool,
    pub rank: u8,
    pub level: u8,
    /// Main stat en valeur fixe : `Hp`, `Atk` ou `Def`.
    pub main: Option<(Stat, f64)>,
    /// `(id d'effet, valeur)` de chaque sub, valeur déjà montée.
    pub effects: Vec<(u16, f64)>,
    /// `unit_id` du porteur, `None` si libre.
    pub owner: Option<u64>,
}

/// Famille de la propriété unique d'une relique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelicFamily {
    Conquest,
    Resolute,
    Valiant,
    Timeless,
    Primal,
    Restore,
}

/// Stat lue par la propriété unique d'une relique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelicStat {
    Hp,
    Atk,
    Def,
    Spd,
}

/// Une relique.
#[derive(Debug, Clone, PartialEq)]
pub struct Relic {
    pub id: u64,
    pub family: RelicFamily,
    pub stat: RelicStat,
    pub upgrade: u8,
    /// Main en % de la base : `HpPct`, `AtkPct` ou `DefPct`.
    pub main: Option<(Stat, f64)>,
    /// Seuil X de la propriété unique.
    pub threshold: f64,
    /// Bonus b (en %) par tranche de X.
    pub bonus: f64,
    /// `unit_id` des monstres qui la portent.
    pub engraved: Vec<u64>,
}

/// Famille et stat lue d'après le `type` de l'export (table de la fiche ; les types absents du
/// compte sont déduits, non confirmés).
pub fn relic_kind(kind: u32) -> Option<(RelicFamily, RelicStat)> {
    use RelicFamily::*;
    use RelicStat::{Atk, Def, Hp, Spd};
    Some(match kind {
        1 => (Conquest, Atk),
        2 => (Conquest, Def),
        3 => (Conquest, Hp),
        4 => (Resolute, Atk),
        5 => (Resolute, Def),
        6 => (Resolute, Hp),
        7 => (Valiant, Spd),
        8 => (Valiant, Def),
        9 => (Valiant, Hp),
        10 => (Timeless, Atk),
        11 => (Timeless, Spd),
        12 => (Timeless, Hp),
        13 => (Primal, Atk),
        14 => (Primal, Spd),
        15 => (Primal, Def),
        16 => (Restore, Hp),
        _ => return None,
    })
}

/// Nom court anglais d'un effet d'artefact (SWEX `mapping.js`), clé de `artifact_weights`.
/// `None` pour un id inconnu.
///
/// Les effets 300–304 et 305–309 suivent l'ordre Feu, Eau, Vent, Lumière, Ténèbres, différent
/// des ids d'élément de l'export (1 Eau, 2 Feu, 3 Vent, 4 Lumière, 5 Ténèbres) : voir
/// [`element_effect`].
pub fn effect_name(id: u16) -> Option<&'static str> {
    Some(match id {
        200 => "ATK Lost HP",
        201 => "DEF Lost HP",
        202 => "SPD Lost HP",
        203 => "SPD Inability",
        204 => "ATK Buff",
        205 => "DEF Buff",
        206 => "SPD Buff",
        207 => "CR Buff",
        208 => "Counter DMG",
        209 => "Co-op DMG",
        210 => "Bomb DMG",
        211 => "Reflect DMG",
        212 => "Crushing DMG",
        213 => "DMG Inability",
        214 => "CD Received",
        215 => "Life Drain",
        216 => "HP Revive",
        217 => "Bar Revive",
        218 => "Extra HP",
        219 => "Extra ATK",
        220 => "Extra DEF",
        221 => "Extra SPD",
        222 => "CD High HP",
        223 => "CD Low HP",
        224 => "CD Single",
        225 => "Counter CD",
        226 => "ATK/DEF Buff",
        300 => "DMG Fire",
        301 => "DMG Water",
        302 => "DMG Wind",
        303 => "DMG Light",
        304 => "DMG Dark",
        305 => "Recv Fire",
        306 => "Recv Water",
        307 => "Recv Wind",
        308 => "Recv Light",
        309 => "Recv Dark",
        400 => "CD S1",
        401 => "CD S2",
        402 => "CD S3",
        403 => "CD S4",
        404 => "S1 Recovery",
        405 => "S2 Recovery",
        406 => "S3 Recovery",
        407 => "S1 Accuracy",
        408 => "S2 Accuracy",
        409 => "S3 Accuracy",
        410 => "CD S3/S4",
        411 => "CD First Hit",
        _ => return None,
    })
}

/// Valeur d'un roll max (SWARFARM, fiche) : 1 roll = cette valeur. `None` si la fiche ne la
/// donne pas.
pub fn max_roll(id: u16) -> Option<f64> {
    Some(match id {
        200..=202 => 14.0,
        204 => 5.0,
        205 => 4.0,
        206 => 6.0,
        208..=210 => 4.0,
        214 => 4.0,
        215 => 8.0,
        218 => 0.3,
        219 | 220 => 4.0,
        221 => 40.0,
        222 => 6.0,
        223 => 12.0,
        224 => 4.0,
        226 => 5.0,
        300..=304 => 5.0,
        305..=309 => 6.0,
        400..=403 | 410 | 411 => 6.0,
        _ => return None,
    })
}

/// Id d'effet « dégâts infligés » (`received` faux) ou « dégâts reçus » (vrai) d'un élément de
/// l'export, ou `None` hors 1 à 5.
pub fn element_effect(element: u8, received: bool) -> Option<u16> {
    let rank = match element {
        2 => 0, // Feu
        1 => 1, // Eau
        3 => 2, // Vent
        4 => 3, // Lumière
        5 => 4, // Ténèbres
        _ => return None,
    };
    Some(if received { 305 } else { 300 } + rank)
}

/// Coût en mana de retrait d'un artefact, selon son rang (1 à 5).
pub fn removal_cost(rank: u8) -> Option<u32> {
    [300, 2_000, 5_000, 15_000, 30_000]
        .get(usize::from(rank).checked_sub(1)?)
        .copied()
}

#[derive(Deserialize)]
pub(crate) struct RawArtifact {
    rid: u64,
    #[serde(default)]
    occupied_id: u64,
    #[serde(rename = "type")]
    kind: u8,
    #[serde(default)]
    attribute: u8,
    #[serde(default)]
    unit_style: u8,
    #[serde(default)]
    rank: u8,
    #[serde(default)]
    level: u8,
    #[serde(default)]
    pri_effect: Vec<f64>,
    #[serde(default)]
    sec_effects: Vec<Vec<f64>>,
}

impl RawArtifact {
    pub(crate) fn into_artifact(self) -> Artifact {
        let element = if self.kind == 1 { self.attribute } else { 0 };
        let archetype = if self.kind == 2 { self.unit_style } else { 0 };
        // ponytail: l'intangible d'élément n'a pas de code connu dans l'export (aucun sur le
        // compte) ; un `attribute` hors 1–5 sur un artefact d'élément compte comme intangible.
        let intangible = self.unit_style == 98 || (self.kind == 1 && !(1..=5).contains(&element));
        let main = match self.pri_effect.as_slice() {
            [100.0, v, ..] => Some((Stat::Hp, *v)),
            [101.0, v, ..] => Some((Stat::Atk, *v)),
            [102.0, v, ..] => Some((Stat::Def, *v)),
            _ => None,
        };
        let effects = self
            .sec_effects
            .iter()
            .filter_map(|e| match e.as_slice() {
                [id, value, ..] => Some((*id as u16, *value)),
                _ => None,
            })
            .collect();
        Artifact {
            id: self.rid,
            slot: self.kind,
            element,
            archetype,
            intangible,
            rank: self.rank,
            level: self.level,
            main,
            effects,
            owner: (self.occupied_id != 0).then_some(self.occupied_id),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct RawRelic {
    rid: u64,
    #[serde(rename = "type")]
    kind: u32,
    #[serde(default)]
    upgrade_curr: u8,
    #[serde(default)]
    pri_effect: Vec<f64>,
    #[serde(default)]
    sec_effect: Vec<f64>,
}

impl RawRelic {
    /// `Err` avec l'avertissement si le `type` est inconnu.
    pub(crate) fn into_relic(self) -> Result<Relic, String> {
        let Some((family, stat)) = relic_kind(self.kind) else {
            return Err(format!(
                "relic {} ignored: unknown type {}",
                self.rid, self.kind
            ));
        };
        let main = match self.pri_effect.as_slice() {
            [100.0, v, ..] => Some((Stat::HpPct, *v)),
            [101.0, v, ..] => Some((Stat::AtkPct, *v)),
            [102.0, v, ..] => Some((Stat::DefPct, *v)),
            _ => None,
        };
        let (threshold, bonus) = match self.sec_effect.as_slice() {
            [_, x, b, ..] => (*x, *b),
            _ => (0.0, 0.0),
        };
        Ok(Relic {
            id: self.rid,
            family,
            stat,
            upgrade: self.upgrade_curr,
            main,
            threshold,
            bonus,
            engraved: Vec::new(),
        })
    }
}
