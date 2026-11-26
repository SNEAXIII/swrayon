//! Lecture de `criteres.toml` (format imposé, clés en français) et résolution des noms contre
//! le bestiaire et le compte. Le résultat, `Config`, ne contient plus que des `unit_id`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bestiary::Bestiary;
use crate::export::{Account, Monster, Stat};
use crate::search::Criteria;
use crate::stats::{self, Fiche};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Par priorité, avec retour en arrière (`assign::priority`) ; `glouton` en est l'ancien nom.
    #[default]
    #[serde(alias = "glouton")]
    Priorite,
    Equilibre,
}

/// Ce que l'outil fait des runes d'un monstre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runage {
    /// Le meilleur build, par priorité.
    Optimiser,
    /// Les runes en place, sans recherche ; elles sortent du pool.
    Garder,
    /// Les runes en place si elles passent les critères, sinon le build le plus modeste qui les
    /// passe, après tous les monstres à optimiser.
    #[serde(alias = "négliger")]
    Negliger,
}

/// Préréglage des main stats des slots 2, 4 et 6 et du runage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phenotype {
    Nuker,
    SwiftNuker,
    Trash,
    TrashSpeed,
}

impl Phenotype {
    /// Main stats des slots 2, 4 et 6 (vide = toutes), et runage.
    fn preset(self) -> ([&'static [Stat]; 3], Runage) {
        use Stat::*;
        match self {
            Phenotype::Nuker => ([&[AtkPct], &[Cd], &[AtkPct]], Runage::Optimiser),
            Phenotype::SwiftNuker => ([&[Spd], &[Cd], &[AtkPct]], Runage::Optimiser),
            Phenotype::Trash => ([&[], &[], &[]], Runage::Negliger),
            Phenotype::TrashSpeed => ([&[Spd], &[], &[]], Runage::Negliger),
        }
    }
}

/// Contenu d'une équipe : décide quels leads s'appliquent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Content {
    #[serde(rename = "dungeon")]
    Dungeon,
    #[serde(rename = "arene")]
    Arena,
    #[serde(rename = "guilde")]
    Guild,
    #[default]
    #[serde(rename = "general")]
    General,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub threshold: u8,
    pub mode: Mode,
    /// `unit_id` des monstres exclus : ni runés, ni donneurs.
    pub excluded: Vec<u64>,
    /// Dans l'ordre du fichier (`assign::greedy` trie par priorité).
    pub targets: Vec<Target>,
    /// Speed tunes de toutes les équipes, dans l'ordre du fichier.
    pub speed_tunes: Vec<SpeedTune>,
    /// Dans l'ordre du fichier.
    pub teams: Vec<Team>,
}

/// Une `[[equipe]]` résolue, pour le simulateur de tours.
#[derive(Debug, Clone, PartialEq)]
pub struct Team {
    pub name: String,
    /// `unit_id` dans l'ordre du TOML : la position à gauche dans le jeu.
    pub members: Vec<u64>,
    /// Vitesses de combat des ennemis, dans l'ordre du TOML.
    pub enemies: Vec<u32>,
    pub boosts: Vec<Boost>,
}

/// Full boost (+100 %) que `booster` donne à chacun de ses tours.
#[derive(Debug, Clone, PartialEq)]
pub struct Boost {
    pub booster: u64,
    /// `None` : tous les autres membres de l'équipe.
    pub target: Option<u64>,
}

/// Un `[[monstre]]` résolu.
#[derive(Debug, Clone)]
pub struct Target {
    pub monster: Monster,
    /// Nom du bestiaire.
    pub name: String,
    /// `i64::MAX` si elle n'est pas écrite (permis hors `optimiser`).
    pub priority: i64,
    pub runage: Runage,
    /// Critères hors speed tune entre monstres : `spd_bonus_pct` posé, et `min`/`max` de `SPD`
    /// sur la vitesse de combat (le min/max de fiche du TOML plus le bonus et le lead,
    /// `ticks_max` et vitesses fixes compris).
    pub criteria: Criteria,
}

/// « `faster` >= `slower` + `gap` » sur la vitesse de combat.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedTune {
    pub faster: u64,
    pub slower: u64,
    pub gap: f64,
}

/// `criteres.toml` tel qu'il s'écrit, avant résolution des noms : la GUI l'édite directement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CriteriaFile {
    #[serde(default = "default_threshold")]
    pub seuil_amelioration: u8,
    #[serde(default = "default_speed_bonus")]
    pub bonus_vitesse: f64,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclus: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monstre: Vec<MonsterEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equipe: Vec<TeamEntry>,
}

impl Default for CriteriaFile {
    /// Les mêmes valeurs qu'un TOML vide.
    fn default() -> Self {
        CriteriaFile {
            seuil_amelioration: default_threshold(),
            bonus_vitesse: default_speed_bonus(),
            mode: Mode::default(),
            exclus: Vec::new(),
            monstre: Vec::new(),
            equipe: Vec::new(),
        }
    }
}

impl CriteriaFile {
    /// Retire le `[[monstre]]` n° i. Si plus aucun ne porte son nom, il sort aussi des équipes
    /// (membres, lead) et des speed tunes et boosts qui le citent.
    pub fn remove_monster(&mut self, i: usize) {
        let name = self.monstre.remove(i).nom;
        let is = |s: &str| s.trim().eq_ignore_ascii_case(name.trim());
        if self.monstre.iter().any(|m| is(&m.nom)) {
            return;
        }
        let cites_tune = |s: &String| parse_speed_tune(s).is_some_and(|(a, b, _)| is(a) || is(b));
        for m in &mut self.monstre {
            m.speed_tune.retain(|s| !cites_tune(s));
        }
        for t in &mut self.equipe {
            t.remove_member(&name);
        }
    }
}

impl TeamEntry {
    /// Retire `name` des membres, et le lead, les speed tunes et les boosts qui le citent.
    pub fn remove_member(&mut self, name: &str) {
        let is = |s: &str| s.trim().eq_ignore_ascii_case(name.trim());
        self.membres.retain(|s| !is(s));
        if self.lead.as_deref().is_some_and(is) {
            self.lead = None;
        }
        self.speed_tune
            .retain(|s| parse_speed_tune(s).is_none_or(|(a, b, _)| !is(a) && !is(b)));
        self.boosts
            .retain(|s| s.split_once(" -> ").is_none_or(|(a, b)| !is(a) && !is(b)));
    }
}

fn default_threshold() -> u8 {
    12
}

// ponytail: bonus de vitesse du compte fixe (15 % par défaut, réglable), pas lu dans l'export.
fn default_speed_bonus() -> f64 {
    15.0
}

/// Un `[[monstre]]` du TOML.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonsterEntry {
    pub nom: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priorite: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runage: Option<Runage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phenotype: Option<Phenotype>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<Vec<String>>,
    /// Absent : celles du phénotype, ou toutes. `Some(vide)` (toutes) s'écrit, car il l'emporte
    /// sur le phénotype.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot2: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot4: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot6: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub min: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub max: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub poids: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticks_max: Option<u32>,
    /// Vitesses fixes seulement : « Nom >= 170 ».
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speed_tune: Vec<String>,
}

/// Une `[[equipe]]` du TOML.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamEntry {
    pub nom: String,
    pub contenu: Content,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// Obligatoire à la lecture : s'écrit même vide.
    pub membres: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speed_tune: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ennemis: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boosts: Vec<String>,
}

pub fn load(
    path: impl AsRef<std::path::Path>,
    account: &Account,
    bestiary: &Bestiary,
) -> Result<Config, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Impossible de lire les critères {} : {e}", path.display()))?;
    parse(&text, account, bestiary).map_err(|e| format!("{} : {e}", path.display()))
}

/// Lit un `CriteriaFile` sans le résoudre ; les erreurs sont préfixées du chemin, comme `load`.
pub fn read(path: impl AsRef<std::path::Path>) -> Result<CriteriaFile, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Impossible de lire les critères {} : {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{} : TOML invalide : {e}", path.display()))
}

/// Écrit `file` en TOML. Les champs absents ou vides sont omis, sauf ceux qui changent la
/// relecture : seuil, bonus, mode, `membres`, et un `slotN = []` (il remplace le phénotype).
pub fn write(path: impl AsRef<std::path::Path>, file: &CriteriaFile) -> Result<(), String> {
    let path = path.as_ref();
    let text = toml::to_string(file)
        .map_err(|e| format!("Impossible de convertir les critères en TOML : {e}"))?;
    std::fs::write(path, text)
        .map_err(|e| format!("Impossible d'écrire les critères {} : {e}", path.display()))
}

pub fn parse(text: &str, account: &Account, bestiary: &Bestiary) -> Result<Config, String> {
    let raw: CriteriaFile = toml::from_str(text).map_err(|e| format!("TOML invalide : {e}"))?;
    resolve(&raw, account, bestiary)
}

/// Résout les noms d'un `CriteriaFile` contre le compte et le bestiaire.
pub fn resolve(
    raw: &CriteriaFile,
    account: &Account,
    bestiary: &Bestiary,
) -> Result<Config, String> {
    let mut excluded = Vec::new();
    for name in &raw.exclus {
        // Un nom exclut tous les exemplaires du compte.
        let found = candidates(name, account, bestiary)?;
        excluded.extend(found.iter().map(|m| m.unit_id));
    }

    let mut targets = Vec::with_capacity(raw.monstre.len());
    for r in &raw.monstre {
        let monster = find_monster(&r.nom, r.unit_id, account, bestiary)?.clone();
        if excluded.contains(&monster.unit_id) {
            return Err(format!("{} est à la fois exclu et à runer", r.nom));
        }
        if targets
            .iter()
            .any(|t: &Target| t.monster.unit_id == monster.unit_id)
        {
            return Err(format!("{} est déclaré deux fois dans [[monstre]]", r.nom));
        }
        let ctx = |e: String| format!("[[monstre]] {} : {e}", r.nom);
        let runage = r
            .runage
            .or(r.phenotype.map(|p| p.preset().1))
            .unwrap_or(Runage::Optimiser);
        let priority = match (r.priorite, runage) {
            (Some(p), _) => p,
            (None, Runage::Optimiser) => {
                return Err(ctx(
                    "priorite manquante (obligatoire en runage optimiser)".into()
                ));
            }
            (None, _) => i64::MAX,
        };
        targets.push(Target {
            name: bestiary
                .name(monster.master_id)
                .unwrap_or(&r.nom)
                .to_string(),
            monster,
            priority,
            runage,
            criteria: Criteria {
                spd_bonus_pct: raw.bonus_vitesse,
                ..criteria(r).map_err(ctx)?
            },
        });
    }

    // Vitesses fixes (index dans `targets`, vitesse de combat), posées après la conversion des
    // min/max de fiche.
    let mut fixed: Vec<(usize, f64)> = Vec::new();
    for (i, r) in raw.monstre.iter().enumerate() {
        for text in &r.speed_tune {
            let speed = parse_speed_tune(text)
                .filter(|(a, _, _)| a.eq_ignore_ascii_case(r.nom.trim()))
                .and_then(|(_, b, gap)| fixed_speed(b, gap.unwrap_or(0)))
                .ok_or_else(|| {
                    format!(
                        "[[monstre]] {} : speed tune « {text} » : seule une vitesse fixe \
                         (« {} >= 170 ») va ici ; entre deux monstres, il va dans [[equipe]]",
                        r.nom,
                        r.nom.trim()
                    )
                })?;
            fixed.push((i, speed));
        }
    }

    // Équipe de chaque `[[monstre]]`, index dans `raw.equipe`.
    let mut team_of: Vec<Option<usize>> = vec![None; targets.len()];
    let mut speed_tunes = Vec::new();
    let mut teams = Vec::with_capacity(raw.equipe.len());
    for (ti, r) in raw.equipe.iter().enumerate() {
        let ctx = |e: String| format!("[[equipe]] {} : {e}", r.nom);
        let member = |name: &str| {
            let found: Vec<usize> = (0..raw.monstre.len())
                .filter(|&i| raw.monstre[i].nom.eq_ignore_ascii_case(name.trim()))
                .collect();
            match found[..] {
                [i] => Ok(i),
                [] => Err(ctx(format!("{name} n'est pas déclaré dans [[monstre]]"))),
                _ => Err(ctx(format!("{name} désigne plusieurs [[monstre]]"))),
            }
        };
        let mut members = Vec::new();
        for name in &r.membres {
            let i = member(name)?;
            if let Some(other) = team_of[i] {
                return Err(ctx(format!(
                    "{name} appartient déjà à l'équipe {}",
                    raw.equipe[other].nom
                )));
            }
            team_of[i] = Some(ti);
            members.push(i);
        }
        let in_team = |name: &str| {
            let i = member(name)?;
            if members.contains(&i) {
                Ok(i)
            } else {
                Err(ctx(format!("{name} n'est pas membre de l'équipe")))
            }
        };

        let lead = r.lead.as_deref().map(in_team).transpose()?;
        if let Some(l) = lead {
            let lead_monster = &targets[l].monster;
            if let Some(skill) = bestiary.lead(lead_monster.master_id) {
                for &i in &members {
                    let pct = lead_spd_pct(skill, r.contenu, targets[i].monster.element);
                    targets[i].criteria.spd_bonus_pct += pct;
                }
            }
        }

        for text in &r.speed_tune {
            let (a, b, gap) = parse_speed_tune(text).ok_or_else(|| {
                ctx(format!(
                    "speed tune « {text} » illisible (attendu : « A >= B » ou « A >= B + 3 »)"
                ))
            })?;
            let a = in_team(a)?;
            if let Some(speed) = fixed_speed(b, gap.unwrap_or(0)) {
                fixed.push((a, speed));
                continue;
            }
            let b = in_team(b)?;
            if a == b {
                return Err(ctx(format!(
                    "speed tune « {text} » : un monstre contre lui-même"
                )));
            }
            // Sans écart : à vitesse égale, le plus à gauche joue d'abord, donc 0 si A est
            // placé avant B, 1 sinon.
            let position = |i: usize| members.iter().position(|&x| x == i);
            let gap = gap.unwrap_or(u32::from(position(a) > position(b)));
            speed_tunes.push(SpeedTune {
                faster: targets[a].monster.unit_id,
                slower: targets[b].monster.unit_id,
                gap: gap as f64,
            });
        }

        let unit = |i: usize| targets[i].monster.unit_id;
        let mut boosts = Vec::with_capacity(r.boosts.len());
        for text in &r.boosts {
            let (a, b) = text.split_once(" -> ").ok_or_else(|| {
                ctx(format!(
                    "boost « {text} » illisible (attendu : « A -> B » ou « A -> tous »)"
                ))
            })?;
            let target = if b.trim().eq_ignore_ascii_case("tous") {
                None
            } else {
                Some(unit(in_team(b)?))
            };
            boosts.push(Boost {
                booster: unit(in_team(a)?),
                target,
            });
        }
        teams.push(Team {
            name: r.nom.clone(),
            members: members.iter().map(|&i| unit(i)).collect(),
            enemies: r.ennemis.clone(),
            boosts,
        });
    }

    // Min/max SPD du TOML sur la fiche → vitesse de combat ; `ticks_max` et les vitesses fixes
    // en sont des minimums.
    for (t, r) in targets.iter_mut().zip(&raw.monstre) {
        let c = &mut t.criteria;
        let bonus = t.monster.base[Fiche::Spd] * c.spd_bonus_pct / 100.0;
        c.min[Fiche::Spd] = c.min[Fiche::Spd].map(|v| v + bonus);
        c.max[Fiche::Spd] = c.max[Fiche::Spd].map(|v| v + bonus);
        if let Some(n) = r.ticks_max {
            tighten_min(c, stats::min_speed_for_ticks(n) as f64);
        }
    }
    for (i, speed) in fixed {
        tighten_min(&mut targets[i].criteria, speed);
    }

    Ok(Config {
        threshold: raw.seuil_amelioration,
        mode: raw.mode,
        excluded,
        targets,
        speed_tunes,
        teams,
    })
}

pub fn tighten_min(c: &mut Criteria, v: f64) {
    c.min[Fiche::Spd] = Some(c.min[Fiche::Spd].map_or(v, |m| m.max(v)));
}

pub fn tighten_max(c: &mut Criteria, v: f64) {
    c.max[Fiche::Spd] = Some(c.max[Fiche::Spd].map_or(v, |m| m.min(v)));
}

fn criteria(r: &MonsterEntry) -> Result<Criteria, String> {
    if r.ticks_max == Some(0) {
        return Err("ticks_max doit valoir au moins 1".into());
    }
    let sets = r
        .sets
        .iter()
        .map(|combo| {
            combo
                .iter()
                .map(|s| match stats::set_id(s) {
                    Some(stats::INTANGIBLE) => Err(
                        "Intangible ne se demande pas : une rune Intangible complète déjà n'importe quel set"
                            .to_string(),
                    ),
                    Some(id) => Ok(id),
                    None => Err(format!("set inconnu : {s}")),
                })
                .collect()
        })
        .collect::<Result<_, String>>()?;
    let preset = r.phenotype.map_or([&[][..]; 3], |p| p.preset().0);
    // Un `slotN` écrit l'emporte sur le phénotype.
    let mains = |names: &Option<Vec<String>>, preset: &[Stat]| match names {
        None => Ok(preset.to_vec()),
        Some(names) => names
            .iter()
            .map(|n| {
                Stat::from_name(n).ok_or_else(|| {
                    format!(
                        "main stat inconnue : {n} (attendu : {})",
                        Stat::ALL.map(Stat::name).join(", ")
                    )
                })
            })
            .collect::<Result<Vec<_>, String>>(),
    };
    let bounds = |map: &BTreeMap<String, f64>| {
        let mut out = [None; 8];
        for (name, &v) in map {
            out[Fiche::from_name(name).ok_or_else(|| Fiche::unknown(name))?] = Some(v);
        }
        Ok::<_, String>(out)
    };
    Ok(Criteria {
        sets,
        slot2: mains(&r.slot2, preset[0])?,
        slot4: mains(&r.slot4, preset[1])?,
        slot6: mains(&r.slot6, preset[2])?,
        min: bounds(&r.min)?,
        max: bounds(&r.max)?,
        weights: stats::stats_from_names(r.poids.iter().map(|(k, &v)| (k.as_str(), v)))?,
        spd_bonus_pct: 0.0,
    })
}

/// Monstres du compte qui portent ce nom (au moins un, sinon erreur).
fn candidates<'a>(
    name: &str,
    account: &'a Account,
    bestiary: &Bestiary,
) -> Result<Vec<&'a Monster>, String> {
    let masters = bestiary.find(name.trim());
    if masters.is_empty() {
        return Err(format!("monstre inconnu du bestiaire : {name}"));
    }
    let found: Vec<&Monster> = account
        .monsters
        .iter()
        .filter(|m| masters.contains(&m.master_id))
        .collect();
    if found.is_empty() {
        return Err(format!("{name} n'est pas dans le compte"));
    }
    Ok(found)
}

/// Un monstre par son nom ; `unit_id` départage les doublons.
fn find_monster<'a>(
    name: &str,
    unit_id: Option<u64>,
    account: &'a Account,
    bestiary: &Bestiary,
) -> Result<&'a Monster, String> {
    let found = candidates(name, account, bestiary)?;
    match (unit_id, &found[..]) {
        (Some(id), _) => found
            .iter()
            .find(|m| m.unit_id == id)
            .copied()
            .ok_or_else(|| format!("aucun {name} du compte n'a l'unit_id {id}")),
        (None, [m]) => Ok(m),
        (None, _) => {
            let list: Vec<String> = found
                .iter()
                .map(|m| {
                    format!(
                        "  unit_id {} : {}, niveau {}, {}★",
                        m.unit_id,
                        element_name(m.element),
                        m.level,
                        m.stars
                    )
                })
                .collect();
            Err(format!(
                "{name} désigne plusieurs monstres du compte, précisez unit_id :\n{}",
                list.join("\n")
            ))
        }
    }
}

/// Nom SWARFARM d'un élément de l'export.
pub fn element_name(id: u8) -> &'static str {
    match id {
        1 => "Water",
        2 => "Fire",
        3 => "Wind",
        4 => "Light",
        5 => "Dark",
        _ => "?",
    }
}

/// Pourcentage de lead SPD que reçoit un membre d'élément `element` (0 si le lead ne touche
/// pas la vitesse ou ne s'applique pas à ce contenu).
pub fn lead_spd_pct(lead: &crate::bestiary::Lead, content: Content, element: u8) -> f64 {
    let applies = match lead.area.as_str() {
        "General" => true,
        "Dungeon" => content == Content::Dungeon,
        "Arena" => content == Content::Arena,
        "Guild" => content == Content::Guild,
        "Element" => lead.element.as_deref() == Some(element_name(element)),
        _ => false,
    };
    if applies && lead.stat == "Attack Speed" {
        lead.amount
    } else {
        0.0
    }
}

/// Droite d'un speed tune lue comme une vitesse de combat fixe (« A >= 170 »), écart compris.
fn fixed_speed(right: &str, gap: u32) -> Option<f64> {
    right.parse::<u32>().ok().map(|v| v as f64 + gap as f64)
}

/// `^(.+?) >= (.+?)(?: \+ (\d+))?$` sans dépendance regex ; l'écart vaut `None` s'il n'est pas
/// écrit.
pub fn parse_speed_tune(s: &str) -> Option<(&str, &str, Option<u32>)> {
    let (a, rest) = s.split_once(" >= ")?;
    let (b, gap) = match rest.rsplit_once(" + ") {
        Some((b, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => {
            (b, Some(n.parse().ok()?))
        }
        _ => (rest, None),
    };
    (!a.trim().is_empty() && !b.trim().is_empty()).then_some((a.trim(), b.trim(), gap))
}
