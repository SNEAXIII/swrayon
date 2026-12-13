//! Artefacts et reliques de l'export, et les tables qui s'y rattachent (voir
//! `docs/artefacts-reliques.md`).

use serde::Deserialize;

use crate::config::element_name;
use crate::export::{Account, Monster, Stat};
use crate::stats::{self, Sheet, Stats};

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
    /// Rang actuel (`rank`) : 5 dès +12, comme une rune montée.
    pub rank: u8,
    /// Rareté d'origine (`natural_rank`), celle que le jeu affiche : 1 Normal à 5 Legend.
    pub natural_rank: u8,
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

impl RelicStat {
    /// La stat de fiche lue.
    pub fn sheet(self) -> Sheet {
        match self {
            RelicStat::Hp => Sheet::Hp,
            RelicStat::Atk => Sheet::Atk,
            RelicStat::Def => Sheet::Def,
            RelicStat::Spd => Sheet::Spd,
        }
    }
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

/// Id de l'effet d'artefact nommé `name` (`effect_name`, casse ignorée), ou `None`.
pub fn effect_id(name: &str) -> Option<u16> {
    (200..=411).find(|&id| effect_name(id).is_some_and(|n| n.eq_ignore_ascii_case(name.trim())))
}

/// Les noms d'effets d'artefact connus, dans l'ordre des ids.
pub fn effect_names() -> Vec<&'static str> {
    (200..=411).filter_map(effect_name).collect()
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

/// Nom d'une rareté d'artefact (`natural_rank`, 1 à 5), comme en jeu ; « ? » hors de 1 à 5.
pub fn rank_name(rank: u8) -> &'static str {
    match rank {
        1 => "Normal",
        2 => "Magic",
        3 => "Rare",
        4 => "Hero",
        5 => "Legend",
        _ => "?",
    }
}

/// Coût en mana de retrait d'un artefact, selon son rang (1 à 5).
pub fn removal_cost(rank: u8) -> Option<u32> {
    [300, 2_000, 5_000, 15_000, 30_000]
        .get(usize::from(rank).checked_sub(1)?)
        .copied()
}

/// L'équipement d'un monstre : au plus deux artefacts (jamais intangibles) et une relique.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Loadout<'a> {
    pub artifacts: [Option<&'a Artifact>; 2],
    pub relic: Option<&'a Relic>,
}

/// L'équipement que `unit_id` porte dans l'export : ses artefacts non intangibles (rangés par slot,
/// deux au plus) et la relique gravée pour lui. Il sert à `current` et au simulateur sans
/// rapport ; la recherche choisit le sien.
// Un troisième artefact porté, impossible en jeu, serait ignoré.
pub fn equipped(account: &Account, unit_id: u64) -> Loadout<'_> {
    let mut worn: Vec<&Artifact> = account
        .artifacts
        .iter()
        .filter(|a| a.owner == Some(unit_id) && !a.intangible)
        .collect();
    worn.sort_by_key(|a| a.slot);
    Loadout {
        artifacts: [worn.first().copied(), worn.get(1).copied()],
        relic: account
            .relics
            .iter()
            .find(|r| r.engraved.contains(&unit_id)),
    }
}

/// Les effets d'artefacts qui touchent les dégâts, additionnés sur l'équipement. Valeurs en
/// points de pourcentage, comme dans l'export.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DmgMods {
    /// CD par slot de skill S1 à S4 (400–403, plus 410 sur S3 et S4).
    pub skill_cd: [f64; 4],
    /// CD du premier coup de chaque skill (411), sur chaque cible.
    pub first_hit_cd: f64,
    /// CD sur une cible unique (224), jamais sur un skill `aoe`.
    pub single_cd: f64,
    /// CD × PV % de la cible (222).
    pub high_hp_cd: f64,
    /// CD × (1 − PV % de la cible) (223).
    pub low_hp_cd: f64,
    /// Dégâts en plus par coup, en % des PV, ATK, DEF et SPD de combat (218–221).
    pub additional: [f64; 4],
    /// Dégâts infligés à un ennemi de l'élément, indexés par id d'élément de l'export moins 1
    /// (300–304).
    pub element_dmg: [f64; 5],
    /// Défense, pour le simulateur : CD reçu (214) et dégâts reçus par élément (305–309).
    pub cd_received: f64,
    pub element_received: [f64; 5],
    /// Effet du buff ATK (204 et 226) : la valeur du buff ATK↑ est multipliée par `1 + x / 100`.
    pub atk_buff: f64,
}

impl DmgMods {
    pub fn of(loadout: &Loadout) -> DmgMods {
        let mut out = DmgMods::default();
        let effects = loadout
            .artifacts
            .iter()
            .flatten()
            .flat_map(|a| a.effects.iter().copied());
        for (id, v) in effects {
            match id {
                400..=403 => out.skill_cd[usize::from(id - 400)] += v,
                410 => {
                    out.skill_cd[2] += v;
                    out.skill_cd[3] += v;
                }
                411 => out.first_hit_cd += v,
                224 => out.single_cd += v,
                222 => out.high_hp_cd += v,
                223 => out.low_hp_cd += v,
                218..=221 => out.additional[usize::from(id - 218)] += v,
                214 => out.cd_received += v,
                204 | 226 => out.atk_buff += v,
                _ => {
                    for element in 1..=5u8 {
                        let slot = usize::from(element - 1);
                        if element_effect(element, false) == Some(id) {
                            out.element_dmg[slot] += v;
                        } else if element_effect(element, true) == Some(id) {
                            out.element_received[slot] += v;
                        }
                    }
                }
            }
        }
        out
    }

    /// Champ par champ : `f(self, other)`.
    fn zip(&self, o: &DmgMods, f: impl Fn(f64, f64) -> f64) -> DmgMods {
        DmgMods {
            skill_cd: std::array::from_fn(|i| f(self.skill_cd[i], o.skill_cd[i])),
            first_hit_cd: f(self.first_hit_cd, o.first_hit_cd),
            single_cd: f(self.single_cd, o.single_cd),
            high_hp_cd: f(self.high_hp_cd, o.high_hp_cd),
            low_hp_cd: f(self.low_hp_cd, o.low_hp_cd),
            additional: std::array::from_fn(|i| f(self.additional[i], o.additional[i])),
            element_dmg: std::array::from_fn(|i| f(self.element_dmg[i], o.element_dmg[i])),
            cd_received: f(self.cd_received, o.cd_received),
            atk_buff: f(self.atk_buff, o.atk_buff),
            element_received: std::array::from_fn(|i| {
                f(self.element_received[i], o.element_received[i])
            }),
        }
    }

    /// La somme, champ par champ.
    pub fn plus(&self, o: &DmgMods) -> DmgMods {
        self.zip(o, |a, b| a + b)
    }

    /// Le max, champ par champ.
    pub fn max(&self, o: &DmgMods) -> DmgMods {
        self.zip(o, f64::max)
    }

    /// Dégâts infligés en plus contre un ennemi d'élément `target` (nom SWARFARM), en points ;
    /// 0 pour `None` ou un élément inconnu (Pure).
    pub fn dmg_vs(&self, target: Option<&str>) -> f64 {
        let Some(target) = target else { return 0.0 };
        (1..=5u8)
            .find(|&e| element_name(e) == target)
            .map_or(0.0, |e| self.element_dmg[usize::from(e - 1)])
    }

    /// Réduction des dégâts reçus d'un ennemi d'élément `attacker` (nom SWARFARM), en points ;
    /// 0 pour un élément inconnu (Pure).
    pub fn received_from(&self, attacker: &str) -> f64 {
        (1..=5u8)
            .find(|&e| element_name(e) == attacker)
            .map_or(0.0, |e| self.element_received[usize::from(e - 1)])
    }

    /// Valeur du buff ATK↑ pour un porteur, en fraction : `base` (0,5) × `1 + x / 100`, tronquée au
    /// point de pourcentage (50 % × 1,11 = 55,5, compté 55 %).
    pub fn atk_buff_value(&self, base: f64) -> f64 {
        (base * 100.0 * (1.0 + self.atk_buff / 100.0) + 1e-9).floor() / 100.0
    }

    /// Dégâts en plus d'un coup, en points de stat, pour des PV, ATK, DEF et SPD de combat.
    pub fn additional_per_hit(&self, hp: f64, atk: f64, def: f64, spd: f64) -> f64 {
        [hp, atk, def, spd]
            .iter()
            .zip(self.additional)
            .map(|(stat, pct)| stat * pct / 100.0)
            .sum()
    }
}

/// La propriété unique d'une relique, sans ses autres champs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RelicProperty {
    pub family: RelicFamily,
    pub stat: RelicStat,
    pub threshold: f64,
    pub bonus: f64,
}

/// Ce que donne la propriété unique d'une relique, en points de pourcentage.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RelicBonus {
    /// % de la base ajoutés aux PV, à l'ATK et à la DEF de combat.
    pub hp_pct: f64,
    pub atk_pct: f64,
    pub def_pct: f64,
    /// Dégâts infligés (Conquest).
    pub dmg_pct: f64,
    /// Réduction des dégâts reçus (Resolute), pour le simulateur, hors `EHP`.
    pub reduction: f64,
}

impl RelicBonus {
    /// Le max, champ par champ.
    pub fn max(&self, o: &RelicBonus) -> RelicBonus {
        RelicBonus {
            hp_pct: self.hp_pct.max(o.hp_pct),
            atk_pct: self.atk_pct.max(o.atk_pct),
            def_pct: self.def_pct.max(o.def_pct),
            dmg_pct: self.dmg_pct.max(o.dmg_pct),
            reduction: self.reduction.max(o.reduction),
        }
    }
}

impl RelicProperty {
    pub fn of(relic: &Relic) -> RelicProperty {
        RelicProperty {
            family: relic.family,
            stat: relic.stat,
            threshold: relic.threshold,
            bonus: relic.bonus,
        }
    }

    /// `floor(stat lue / X) × b` ; `combat` : PV, ATK, DEF et SPD de combat sans buffs (index de
    /// `Sheet`).
    pub fn bonus(&self, combat: &Stats) -> RelicBonus {
        let read = combat[self.stat.sheet()];
        let n = if self.threshold > 0.0 {
            (read / self.threshold).floor().max(0.0)
        } else {
            0.0
        };
        let v = n * self.bonus;
        let mut out = RelicBonus::default();
        match self.family {
            RelicFamily::Valiant => out.atk_pct = v,
            RelicFamily::Timeless => out.def_pct = v,
            RelicFamily::Primal => out.hp_pct = v,
            // ponytail: Conquest entre dans le terme additif DMG% (choix prudent, aucune source ne
            // dit s'il multiplie à part ; écart 1 à 1,5 %).
            RelicFamily::Conquest => out.dmg_pct = v,
            RelicFamily::Resolute => out.reduction = v,
            // ponytail: Restore (soins) n'a pas d'effet sur les dégâts ni les stats : ignorée.
            RelicFamily::Restore => {}
        }
        out
    }
}

/// La propriété unique de `relic` sur des stats de combat sans buffs.
// ponytail: Valiant, Timeless et Primal comptent en % de la base (hypothèse, non vérifiée en jeu).
pub fn relic_bonus(relic: &Relic, combat: &Stats) -> RelicBonus {
    RelicProperty::of(relic).bonus(combat)
}

/// Tout ce qu'un équipement fixe change pour un monstre, prêt à porter dans les critères.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GearEffects {
    /// Apport des mains à la fiche (artefacts en valeur fixe, relique en % de la base).
    pub points: Stats,
    pub mods: DmgMods,
    pub relic: Option<RelicProperty>,
}

impl GearEffects {
    pub fn of(m: &Monster, loadout: &Loadout) -> GearEffects {
        GearEffects {
            points: stats::gear_points(m, loadout),
            mods: DmgMods::of(loadout),
            relic: loadout.relic.map(RelicProperty::of),
        }
    }

    /// Ajoute l'apport des mains à une fiche de runes.
    pub fn apply(&self, sheet: Stats) -> Stats {
        std::array::from_fn(|i| sheet[i] + self.points[i])
    }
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
    natural_rank: u8,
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
            natural_rank: self.natural_rank,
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
