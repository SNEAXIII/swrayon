//! Lecture de `criteres.toml` (format imposé, clés en français) et résolution des noms contre
//! le bestiaire et le compte. Le résultat, `Config`, ne contient plus que des `unit_id`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bestiary::{Bestiary, Lead};
use crate::derived::{DEFAULT_TARGET_DEF, DamageSkill, Derived, DerivedCriteria};
use crate::dungeons::{Dungeons, Summary};
use crate::export::{Account, Monster, Rune, Stat};
use crate::search::Criteria;
use crate::skills::{Skills, Var};
use crate::stats::{self, Sheet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Par priorité, avec retour en arrière (`assign::priority`) ; `glouton` en est l'ancien nom.
    #[default]
    #[serde(alias = "priorite", alias = "glouton")]
    Priority,
    #[serde(alias = "equilibre")]
    Balanced,
}

/// Ce que l'outil fait des runes d'un monstre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuneMode {
    /// Le meilleur build, par priorité.
    #[serde(alias = "optimiser")]
    Optimize,
    /// Les runes en place, sans recherche ; elles sortent du pool.
    #[serde(alias = "garder")]
    Keep,
    /// Les runes en place si elles passent les critères, sinon le build le plus modeste qui les
    /// passe, après tous les monstres à optimiser.
    #[serde(alias = "negliger", alias = "négliger")]
    Neglect,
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
    fn preset(self) -> ([&'static [Stat]; 3], RuneMode) {
        use Stat::*;
        match self {
            Phenotype::Nuker => ([&[AtkPct], &[Cd], &[AtkPct]], RuneMode::Optimize),
            Phenotype::SwiftNuker => ([&[Spd], &[Cd], &[AtkPct]], RuneMode::Optimize),
            Phenotype::Trash => ([&[], &[], &[]], RuneMode::Neglect),
            Phenotype::TrashSpeed => ([&[Spd], &[], &[]], RuneMode::Neglect),
        }
    }
}

/// Contenu d'une équipe : décide quels leads s'appliquent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Content {
    #[serde(rename = "dungeon")]
    Dungeon,
    #[serde(rename = "arena", alias = "arene")]
    Arena,
    #[serde(rename = "guild", alias = "guilde")]
    Guild,
    #[default]
    #[serde(rename = "general")]
    General,
    /// Rift Raid : les leads de toutes les équipes `raid` s'appliquent à tous leurs membres.
    #[serde(rename = "raid")]
    Raid,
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
    /// À afficher avant le rapport.
    pub warnings: Vec<String>,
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
    pub rune_mode: RuneMode,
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
    #[serde(default = "default_threshold", alias = "seuil_amelioration")]
    pub min_upgrade: u8,
    #[serde(default = "default_speed_bonus", alias = "bonus_vitesse")]
    pub speed_bonus: f64,
    #[serde(default)]
    pub mode: Mode,
    /// `EHP` et `EHP_D` sur les stats de combat (tours, guilde, lead : par défaut) ; `false` :
    /// sur la fiche, comme SWOP.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub ehp_combat: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty", alias = "exclus")]
    pub excluded: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        rename = "monster",
        alias = "monstre"
    )]
    pub monsters: Vec<MonsterEntry>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        rename = "team",
        alias = "equipe"
    )]
    pub teams: Vec<TeamEntry>,
}

impl Default for CriteriaFile {
    /// Les mêmes valeurs qu'un TOML vide.
    fn default() -> Self {
        CriteriaFile {
            min_upgrade: default_threshold(),
            speed_bonus: default_speed_bonus(),
            mode: Mode::default(),
            ehp_combat: true,
            excluded: Vec::new(),
            monsters: Vec::new(),
            teams: Vec::new(),
        }
    }
}

impl CriteriaFile {
    /// Un critère demande les skills SWARFARM : un `DMG` ou un `skill` écrit.
    pub fn needs_skills(&self) -> bool {
        self.monsters
            .iter()
            // Même test que `damage_skill` : un poids nul ne compte pas.
            .any(|m| {
                m.skill.is_some()
                    || m.min.contains_key("DMG")
                    || m.weights.get("DMG").is_some_and(|&w| w != 0.0)
            })
    }

    /// Une équipe nomme son donjon.
    pub fn needs_dungeons(&self) -> bool {
        self.teams.iter().any(|t| t.dungeon.is_some())
    }

    /// Retire le `[[monstre]]` n° i. Si plus aucun ne porte son nom, il sort aussi des équipes
    /// (membres, lead) et des speed tunes et boosts qui le citent.
    pub fn remove_monster(&mut self, i: usize) {
        let name = self.monsters.remove(i).name;
        let is = |s: &str| s.trim().eq_ignore_ascii_case(name.trim());
        if self.monsters.iter().any(|m| is(&m.name)) {
            return;
        }
        for t in &mut self.teams {
            t.remove_member(&name);
        }
    }
}

impl TeamEntry {
    /// Retire `name` des membres, et le lead, les speed tunes et les boosts qui le citent.
    pub fn remove_member(&mut self, name: &str) {
        let is = |s: &str| s.trim().eq_ignore_ascii_case(name.trim());
        self.members.retain(|s| !is(s));
        if self.lead.as_deref().is_some_and(is) {
            self.lead = None;
        }
        self.speed_tune
            .retain(|s| parse_speed_tune(s).is_none_or(|(a, b, _)| !is(a) && !is(b)));
        self.boosts
            .retain(|s| s.split_once(" -> ").is_none_or(|(a, b)| !is(a) && !is(b)));
    }
}

fn yes() -> bool {
    true
}

fn is_yes(b: &bool) -> bool {
    *b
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
    #[serde(alias = "nom")]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "priorite")]
    pub priority: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "runage")]
    pub rune_mode: Option<RuneMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phenotype: Option<Phenotype>,
    /// Slot du skill de `DMG` ; absent : le plus haut qui a une formule de dégâts gérée.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<u8>,
    /// ACC min = RES max des ennemis du donjon de l'équipe − 15, poids ACC à 0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cap_acc: bool,
    /// CR min pour 100 % contre tous les ennemis du donjon (lead CR et avantage d'élément),
    /// poids CR à 0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cap_crit: bool,
    /// `cap_acc` et `cap_crit` sur le boss seul au lieu du pire ennemi du donjon.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cap_boss: bool,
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", alias = "poids")]
    pub weights: BTreeMap<String, f64>,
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
    #[serde(alias = "nom")]
    pub name: String,
    #[serde(alias = "contenu")]
    pub content: Content,
    /// `Giant's Keep B12` : remplit `ennemis` s'il est vide et donne la cible des dégâts.
    #[serde(skip_serializing_if = "Option::is_none", alias = "donjon")]
    pub dungeon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// Obligatoire à la lecture : s'écrit même vide.
    #[serde(alias = "membres")]
    pub members: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speed_tune: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", alias = "ennemis")]
    pub enemies: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boosts: Vec<String>,
    /// Cible des dégâts écrite à la main : l'emporte sur celle du donjon.
    #[serde(skip_serializing_if = "Option::is_none", alias = "cible")]
    pub target: Option<DamageTarget>,
    /// Buff « Hausse ATK » sur l'équipe : +50 % de l'ATK totale de combat, pour `DMG`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub atk_buff: bool,
    /// Tous les membres jouent après le boss du donjon : vitesse de combat au plus SPD du boss − 1.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub after_boss: bool,
}

/// Cible des dégâts d'une équipe. Sa SPD (`TARGET_SPEED`) reste celle du boss du donjon, ou 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DamageTarget {
    #[serde(alias = "pv")]
    pub hp: f64,
    /// Absente : 800.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub def: Option<f64>,
}

// ponytail: tours au max et compétence de guilde à +5 %, en dur ; à lire dans l'export si un
// compte n'est pas au max. Tours : PV, ATK et DEF +20 % de la base, CD +25 points, ATK +21 % pour
// l'élément du monstre ; guilde : PV, ATK et DEF +5 %.
const TOWER_PCT: f64 = 20.0;
const ELEMENT_ATK_PCT: f64 = 21.0;
const GUILD_PCT: f64 = 5.0;
const TOWER_CD: f64 = 25.0;
/// Set Fight : +8 % de l'ATK de base de chaque allié de l'équipe, par set porté.
const FIGHT_PCT: f64 = 8.0;

const MISSING_SKILLS: &str = "SWARFARM skills missing: run `swrayon bestiary`";
const MISSING_DUNGEONS: &str = "SWARFARM dungeons missing: run `swrayon bestiary`";

pub fn load(
    path: impl AsRef<std::path::Path>,
    account: &Account,
    bestiary: &Bestiary,
) -> Result<Config, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read the criteria {}: {e}", path.display()))?;
    parse(&text, account, bestiary).map_err(|e| format!("{} : {e}", path.display()))
}

/// Lit un `CriteriaFile` sans le résoudre ; les erreurs sont préfixées du chemin, comme `load`.
pub fn read(path: impl AsRef<std::path::Path>) -> Result<CriteriaFile, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read the criteria {}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: invalid TOML: {e}", path.display()))
}

/// Écrit `file` en TOML. Les champs absents ou vides sont omis, sauf ceux qui changent la
/// relecture : seuil, bonus, mode, `membres`, et un `slotN = []` (il remplace le phénotype).
pub fn write(path: impl AsRef<std::path::Path>, file: &CriteriaFile) -> Result<(), String> {
    let path = path.as_ref();
    let text =
        toml::to_string(file).map_err(|e| format!("Cannot convert the criteria to TOML: {e}"))?;
    std::fs::write(path, text)
        .map_err(|e| format!("Cannot write the criteria {}: {e}", path.display()))
}

/// Sans skills ni donjons : un `DMG`, un `skill` ou un `donjon` y est refusé faute de cache.
/// `compute` passe par `read` + `resolve` avec les caches.
pub fn parse(text: &str, account: &Account, bestiary: &Bestiary) -> Result<Config, String> {
    let raw: CriteriaFile = toml::from_str(text).map_err(|e| format!("invalid TOML: {e}"))?;
    resolve(&raw, account, bestiary, None, None)
}

/// Résout les noms d'un `CriteriaFile` contre le compte et le bestiaire. `skills` et `dungeons`
/// ne servent que si un critère en a besoin (`CriteriaFile::needs_skills`, `needs_dungeons`).
pub fn resolve(
    raw: &CriteriaFile,
    account: &Account,
    bestiary: &Bestiary,
    skills: Option<&Skills>,
    dungeons: Option<&Dungeons>,
) -> Result<Config, String> {
    let mut excluded = Vec::new();
    for name in &raw.excluded {
        // Un nom exclut tous les exemplaires du compte.
        let found = candidates(name, account, bestiary)?;
        excluded.extend(found.iter().map(|m| m.unit_id));
    }

    let mut targets = Vec::with_capacity(raw.monsters.len());
    // Slot du skill de `DMG` de chaque `[[monstre]]`, pour les avertissements.
    let mut skill_slots = Vec::with_capacity(raw.monsters.len());
    for r in &raw.monsters {
        let monster = find_monster(&r.name, r.unit_id, account, bestiary)?.clone();
        if excluded.contains(&monster.unit_id) {
            return Err(format!("{} is both excluded and to be runed", r.name));
        }
        if targets
            .iter()
            .any(|t: &Target| t.monster.unit_id == monster.unit_id)
        {
            return Err(format!("{} is declared twice in [[monster]]", r.name));
        }
        let ctx = |e: String| format!("[[monster]] {}: {e}", r.name);
        let rune_mode = r
            .rune_mode
            .or(r.phenotype.map(|p| p.preset().1))
            .unwrap_or(RuneMode::Optimize);
        let priority = match (r.priority, rune_mode) {
            (Some(p), _) => p,
            (None, RuneMode::Optimize) => {
                return Err(ctx(
                    "missing priority (required with rune_mode optimize)".into()
                ));
            }
            (None, _) => i64::MAX,
        };
        let mut criteria = criteria(r).map_err(ctx)?;
        let d = &mut criteria.derived;
        let skill = damage_skill(r, &monster, d, skills).map_err(ctx)?;
        d.skill = skill.as_ref().map(|(_, s)| s.clone());
        skill_slots.push(skill.map(|(slot, _)| slot));
        d.combat_pct = [
            TOWER_PCT + GUILD_PCT,
            TOWER_PCT + ELEMENT_ATK_PCT + GUILD_PCT,
            TOWER_PCT + GUILD_PCT,
        ];
        d.cd_points = TOWER_CD;
        d.ehp_combat = raw.ehp_combat;
        targets.push(Target {
            name: bestiary
                .name(monster.master_id)
                .unwrap_or(&r.name)
                .to_string(),
            monster,
            priority,
            rune_mode,
            criteria: Criteria {
                spd_bonus_pct: raw.speed_bonus,
                ..criteria
            },
        });
    }

    // Vitesses fixes (index dans `targets`, vitesse de combat), posées après la conversion des
    // min/max de fiche.
    let mut fixed: Vec<(usize, f64)> = Vec::new();
    for (i, r) in raw.monsters.iter().enumerate() {
        for text in &r.speed_tune {
            let speed = parse_speed_tune(text)
                .filter(|(a, _, _)| a.eq_ignore_ascii_case(r.name.trim()))
                .and_then(|(_, b, gap)| fixed_speed(b, gap.unwrap_or(0)))
                .ok_or_else(|| {
                    format!(
                        "[[monster]] {}: speed tune \"{text}\": only a fixed speed \
                         (\"{} >= 170\") goes here; between two monsters, it goes in [[team]]",
                        r.name,
                        r.name.trim()
                    )
                })?;
            fixed.push((i, speed));
        }
    }

    // Équipe de chaque `[[monstre]]`, index dans `raw.equipe`.
    let mut team_of: Vec<Option<usize>> = vec![None; targets.len()];
    // Lead CR reçu par chaque `[[monstre]]`, pour `cap_crit`.
    let mut lead_cr = vec![0.0; targets.len()];
    // Membres de toutes les équipes `raid` : chaque lead de raid s'applique à eux tous. Un nom
    // inconnu est signalé par la boucle des équipes.
    let raid_members: Vec<usize> = raw
        .teams
        .iter()
        .filter(|t| t.content == Content::Raid)
        .flat_map(|t| &t.members)
        .filter_map(|name| {
            raw.monsters
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(name.trim()))
        })
        .collect();
    let mut speed_tunes = Vec::new();
    let mut teams = Vec::with_capacity(raw.teams.len());
    // Le donjon de chaque équipe, résumé.
    let mut summaries: Vec<Option<Summary>> = Vec::with_capacity(raw.teams.len());
    for (ti, r) in raw.teams.iter().enumerate() {
        let ctx = |e: String| format!("[[team]] {}: {e}", r.name);
        let summary = r
            .dungeon
            .as_deref()
            .map(|name| {
                let floor = dungeons
                    .ok_or(MISSING_DUNGEONS)?
                    .floor(name)
                    .ok_or_else(|| {
                        format!("unknown dungeon: {name} (format: \"Giant's Keep B12\")")
                    })?;
                floor
                    .summary()
                    .ok_or_else(|| format!("dungeon {name} has no boss"))
            })
            .transpose()
            .map_err(ctx)?;
        let member = |name: &str| {
            let found: Vec<usize> = (0..raw.monsters.len())
                .filter(|&i| raw.monsters[i].name.eq_ignore_ascii_case(name.trim()))
                .collect();
            match found[..] {
                [i] => Ok(i),
                [] => Err(ctx(format!("{name} is not declared in [[monster]]"))),
                _ => Err(ctx(format!("{name} matches several [[monster]]"))),
            }
        };
        let mut members = Vec::new();
        for name in &r.members {
            let i = member(name)?;
            if let Some(other) = team_of[i] {
                return Err(ctx(format!(
                    "{name} already belongs to team {}",
                    raw.teams[other].name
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
                Err(ctx(format!("{name} is not a member of the team")))
            }
        };

        // Sets Fight imposés par les critères des membres (la combinaison qui en a le moins) :
        // +8 % de l'ATK de base à chaque membre de l'équipe, par set. Un Fight porté sans être
        // demandé n'est pas compté.
        let fights: usize = members
            .iter()
            .map(|&i| {
                let sets = &targets[i].criteria.sets;
                sets.iter()
                    .map(|combo| combo.iter().filter(|&&s| s == stats::FIGHT).count())
                    .min()
                    .unwrap_or(0)
            })
            .sum();
        for &i in &members {
            let d = &mut targets[i].criteria.derived;
            d.combat_pct[1] += FIGHT_PCT * fights as f64;
            d.atk_buff |= r.atk_buff;
        }
        let lead = r.lead.as_deref().map(in_team).transpose()?;
        if let Some(l) = lead {
            let lead_monster = &targets[l].monster;
            if let Some(skill) = bestiary.lead(lead_monster.master_id) {
                let led = if r.content == Content::Raid {
                    &raid_members
                } else {
                    &members
                };
                for &i in led {
                    let element = targets[i].monster.element;
                    let pct = |f| lead_pct(skill, r.content, element, f);
                    let c = &mut targets[i].criteria;
                    c.spd_bonus_pct += pct(Sheet::Spd);
                    for (p, f) in
                        c.derived
                            .combat_pct
                            .iter_mut()
                            .zip([Sheet::Hp, Sheet::Atk, Sheet::Def])
                    {
                        *p += pct(f);
                    }
                    c.derived.cd_points += pct(Sheet::Cd);
                    lead_cr[i] += pct(Sheet::Cr);
                }
            }
        }

        for text in &r.speed_tune {
            let (a, b, gap) = parse_speed_tune(text).ok_or_else(|| {
                ctx(format!(
                    "unreadable speed tune \"{text}\" (expected: \"A >= B\" or \"A >= B + 3\")"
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
                    "speed tune \"{text}\": a monster against itself"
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
                    "unreadable boost \"{text}\" (expected: \"A -> B\" or \"A -> all\")"
                ))
            })?;
            let target = if ["all", "tous"]
                .iter()
                .any(|w| b.trim().eq_ignore_ascii_case(w))
            {
                None
            } else {
                Some(unit(in_team(b)?))
            };
            boosts.push(Boost {
                booster: unit(in_team(a)?),
                target,
            });
        }
        // Un `ennemis` écrit l'emporte sur le donjon.
        let enemies = match &summary {
            // En raid, pas de cut : le boss rejoue entre les tours de l'équipe, c'est normal.
            Some(_) if r.content == Content::Raid => Vec::new(),
            // Une vitesse 0 (boss de raid sans vitesse connue) ne joue jamais : rien à simuler.
            Some(s) if r.enemies.is_empty() => [
                s.fastest_trash,
                s.mini_boss.as_ref().map(|e| e.spd),
                Some(s.boss.spd),
            ]
            .into_iter()
            .flatten()
            .filter(|&v| v > 0)
            .collect(),
            _ => r.enemies.clone(),
        };
        teams.push(Team {
            name: r.name.clone(),
            members: members.iter().map(|&i| unit(i)).collect(),
            enemies,
            boosts,
        });
        summaries.push(summary);
    }

    // Min/max SPD du TOML sur la fiche → vitesse de combat ; `ticks_max` et les vitesses fixes
    // en sont des minimums.
    let mut warnings = Vec::new();
    for (i, (t, r)) in targets.iter_mut().zip(&raw.monsters).enumerate() {
        let c = &mut t.criteria;
        let bonus = t.monster.base[Sheet::Spd] * c.spd_bonus_pct / 100.0;
        c.min[Sheet::Spd] = c.min[Sheet::Spd].map(|v| v + bonus);
        // Une fiche à v joue à ceil(v + bonus) : le maximum se lit en vitesse de combat arrondie
        // vers le haut, sinon min = max (une vitesse exacte) se croiserait (158,3 → 158 < 159).
        c.max[Sheet::Spd] = c.max[Sheet::Spd].map(|v| stats::ceil_speed(v + bonus));
        if let Some(n) = r.ticks_max {
            tighten_min(c, stats::min_speed_for_ticks(n) as f64);
        }

        // Cible des dégâts : la `cible` de l'équipe, sinon le boss de son donjon.
        let team = team_of[i].map(|ti| (&raw.teams[ti], summaries[ti].as_ref()));
        let summary = team.and_then(|(_, s)| s);
        let boss = summary.map(|s| &s.boss);
        let target = team.and_then(|(e, _)| e.target.as_ref());
        if let (Some(b), Some((e, _))) = (boss, team)
            && e.after_boss
        {
            tighten_max(c, f64::from(b.spd) - 1.0);
        }
        let d = &mut c.derived;
        if let Some(b) = boss {
            (d.target_hp, d.target_def, d.target_spd) =
                (f64::from(b.hp), f64::from(b.def), f64::from(b.spd));
        }
        if let Some(target) = target {
            d.target_hp = target.hp;
            d.target_def = target.def.unwrap_or(DEFAULT_TARGET_DEF);
        }
        // Un boss sans PV connus (Rift Raid R5) compte comme pas de boss.
        if boss.is_none_or(|b| b.hp == 0)
            && target.is_none()
            && let (Some(slot), Some(s)) = (skill_slots[i], &d.skill)
            && s.formula.vars().contains(&Var::TargetHp)
        {
            warnings.push(format!(
                "{}: skill {slot} hits the target's max HP, unknown without a dungeon or a team \
                 target: it counts as 0 in DMG",
                r.name
            ));
        }
        match summary {
            None => {
                // Sans donjon (raid, arène…) : crit contre une cible neutre, lead CR seul.
                if r.cap_crit {
                    cap_stat(c, Sheet::Cr, (100.0 - lead_cr[i]).max(0.0));
                }
                if r.cap_acc {
                    warnings.push(format!(
                        "{}: cap_acc needs a [[team]] with a dungeon (enemy RES): no effect",
                        r.name
                    ));
                }
            }
            Some(s) => {
                // Les ennemis visés : le boss seul, ou tous ceux du donjon.
                let (max_res, elements) = if r.cap_boss {
                    (s.boss.res, std::slice::from_ref(&s.boss.element))
                } else {
                    (s.max_res, &s.elements[..])
                };
                if r.cap_acc {
                    let res = f64::from(max_res);
                    cap_stat(c, Sheet::Acc, (res - 15.0).max(0.0));
                    c.derived.boss_res = Some(res);
                }
                if r.cap_crit {
                    // Le pire ennemi : +15 seulement avec l'avantage sur tous ; le désavantage
                    // n'est pas compté. Cristaux et tours (Pure, neutres pour tous) ne comptent pas.
                    let mut elements = elements.iter().filter(|e| *e != "Pure").peekable();
                    let advantage = elements.peek().is_some()
                        && elements.all(|e| has_advantage(t.monster.element, e));
                    let bonus = lead_cr[i] + if advantage { 15.0 } else { 0.0 };
                    cap_stat(c, Sheet::Cr, (100.0 - bonus).max(0.0));
                }
            }
        }
    }
    for (i, speed) in fixed {
        tighten_min(&mut targets[i].criteria, speed);
    }
    // En dernier : skill, cible, % et bonus de vitesse sont posés.
    for t in &mut targets {
        let c = &mut t.criteria;
        c.derived.set_without(&t.monster, c.spd_bonus_pct);
        let worn: Vec<_> = account
            .runes
            .iter()
            .filter(|r| r.owner == Some(t.monster.unit_id))
            .collect();
        dmg_weights(c, &t.monster, &worn);
    }

    Ok(Config {
        threshold: raw.min_upgrade,
        mode: raw.mode,
        excluded,
        targets,
        speed_tunes,
        teams,
        warnings,
    })
}

/// Un poids `DMG` devient des poids de fiche : chaque stat pèse ce qu'un roll d'elle ajoute au
/// `DMG` du build actuel, la plus utile prenant le poids entier. Un skill sur les PV max de la
/// cible pondère donc surtout `CD`. Linéaire, donc aussi rapide que des poids écrits ; le min
/// `DMG` reste exact.
fn dmg_weights(c: &mut Criteria, m: &Monster, worn: &[&Rune]) {
    let w = std::mem::take(&mut c.derived.weights[Derived::Dmg as usize]);
    let dmg = |f: &stats::Stats| {
        let speed = stats::ceil_speed(f[Sheet::Spd] + m.base[Sheet::Spd] * c.spd_bonus_pct / 100.0);
        c.derived.values(m, f, speed)[0]
    };
    let sheet = stats::sheet_stats(m, worn, None);
    let v0 = dmg(&sheet);
    if w == 0.0 || v0 <= 0.0 {
        return;
    }
    let gains = [Sheet::Hp, Sheet::Atk, Sheet::Def, Sheet::Spd, Sheet::Cd].map(|f| {
        let mut up = sheet;
        up[f] += stats::ROLL[f]
            * if f as usize <= Sheet::Def as usize {
                m.base[f] / 100.0
            } else {
                1.0
            };
        (f, dmg(&up) / v0 - 1.0)
    });
    let best = gains.iter().map(|g| g.1).fold(0.0, f64::max);
    for (f, g) in gains {
        c.weights[f] += w * g / best;
    }
}

/// Le skill de `DMG` d'un monstre et son slot, s'il a un minimum ou un poids `DMG` ou un
/// `skill` écrit.
fn damage_skill(
    r: &MonsterEntry,
    m: &Monster,
    d: &DerivedCriteria,
    skills: Option<&Skills>,
) -> Result<Option<(u8, DamageSkill)>, String> {
    let dmg = Derived::Dmg as usize;
    if r.skill.is_none() && d.min[dmg].is_none() && d.weights[dmg] == 0.0 {
        return Ok(None);
    }
    let skills = skills.ok_or(MISSING_SKILLS)?;
    let mut own = m.skills.iter().filter_map(|&(id, _)| skills.get(id));
    match r.skill {
        Some(slot) => {
            let s = own
                .find(|s| u8::try_from(s.slot) == Ok(slot))
                .ok_or_else(|| format!("no skill {slot}"))?;
            let skill = DamageSkill::new(s, m)
                .map_err(|e| format!("skill {slot} ({}) rejected: {e}", s.name))?;
            Ok(Some((slot, skill)))
        }
        None => {
            let slot = default_damage_slot(m, skills)
                .ok_or_else(|| format!("DMG without a supported damage skill for {}", r.name))?;
            let s = own
                .find(|s| u8::try_from(s.slot) == Ok(slot))
                .expect("slot found among its skills");
            Ok(Some((slot, DamageSkill::new(s, m)?)))
        }
    }
}

/// Le slot de `DMG` par défaut : le plus haut des skills de `m` qui n'est pas passif et dont la
/// formule est gérée.
pub fn default_damage_slot(m: &Monster, skills: &Skills) -> Option<u8> {
    m.skills
        .iter()
        .filter_map(|&(id, _)| skills.get(id))
        .filter(|s| !s.passive && s.formula().is_ok())
        .filter_map(|s| u8::try_from(s.slot).ok())
        .max()
}

pub fn tighten_min(c: &mut Criteria, v: f64) {
    raise_min(&mut c.min[Sheet::Spd], v);
}

fn raise_min(min: &mut Option<f64>, v: f64) {
    *min = Some(min.map_or(v, |m| m.max(v)));
}

pub fn tighten_max(c: &mut Criteria, v: f64) {
    c.max[Sheet::Spd] = Some(c.max[Sheet::Spd].map_or(v, |m| m.min(v)));
}

/// CR et RES ne servent plus au-delà de 100, ni l'ACC au-delà de 85 (une cible résiste toujours
/// à 15 %, et sa RES ne dépasse pas 100) : leur poids s'arrête là.
const DEFAULT_SCORE_CAP: [Option<f64>; 8] = {
    let mut cap = [None; 8];
    cap[Sheet::Cr as usize] = Some(100.0);
    cap[Sheet::Res as usize] = Some(100.0);
    cap[Sheet::Acc as usize] = Some(85.0);
    cap
};

/// Le cap d'une stat (`cap_acc`, `cap_crit`) : minimum, plafond de score, et un poids s'il n'y
/// en a pas. Le minimum force le cap, donc le poids plafonné ne change pas le build retenu ; il
/// fait seulement essayer d'abord les runes qui portent la stat.
fn cap_stat(c: &mut Criteria, f: Sheet, v: f64) {
    raise_min(&mut c.min[f], v);
    c.score_cap[f] = Some(c.min[f].unwrap_or(v));
    if c.weights[f] <= 0.0 {
        c.weights[f] = 1.0;
    }
}

fn criteria(r: &MonsterEntry) -> Result<Criteria, String> {
    if r.ticks_max == Some(0) {
        return Err("ticks_max must be at least 1".into());
    }
    let sets: Vec<Vec<u8>> = r
        .sets
        .iter()
        .map(|combo| {
            combo
                .iter()
                .map(|s| match stats::set_id(s) {
                    Some(stats::INTANGIBLE) => Err(
                        "Intangible is not requested: an Intangible rune already completes any set"
                            .to_string(),
                    ),
                    Some(id) => Ok(id),
                    None => Err(format!("unknown set: {s}")),
                })
                .collect()
        })
        .collect::<Result<_, String>>()?;
    if let Some((names, _)) = r
        .sets
        .iter()
        .zip(&sets)
        .find(|(_, ids)| ids.iter().map(|&i| stats::set_pieces(i)).sum::<usize>() > 6)
    {
        return Err(format!(
            "impossible combination: {} needs more than 6 runes",
            names.join(" + ")
        ));
    }
    let preset = r.phenotype.map_or([&[][..]; 3], |p| p.preset().0);
    // Un `slotN` écrit l'emporte sur le phénotype.
    let mains = |names: &Option<Vec<String>>, preset: &[Stat]| match names {
        None => Ok(preset.to_vec()),
        Some(names) => names
            .iter()
            .map(|n| {
                Stat::from_name(n).ok_or_else(|| {
                    format!(
                        "unknown main stat: {n} (expected: {})",
                        Stat::ALL.map(Stat::name).join(", ")
                    )
                })
            })
            .collect::<Result<Vec<_>, String>>(),
    };
    // Stats de fiche, et stats dérivées à part.
    let bounds = |map: &BTreeMap<String, f64>| {
        let (mut sheet, mut derived) = ([None; 8], [None; 3]);
        for (name, &v) in map {
            match Derived::from_name(name) {
                Some(d) => derived[d as usize] = Some(v),
                None => {
                    sheet[Sheet::from_name(name).ok_or_else(|| Sheet::unknown(name))?] = Some(v)
                }
            }
        }
        Ok::<_, String>((sheet, derived))
    };
    let (min, derived_min) = bounds(&r.min)?;
    let (max, derived_max) = bounds(&r.max)?;
    if let Some(d) = Derived::ALL
        .into_iter()
        .find(|&d| derived_max[d as usize].is_some())
    {
        return Err(format!(
            "max.{} rejected: DMG, EHP and EHP_D only take a min or a weight",
            d.name()
        ));
    }
    let (weights, derived_weights) = bounds(&r.weights)?;
    Ok(Criteria {
        sets,
        slot2: mains(&r.slot2, preset[0])?,
        slot4: mains(&r.slot4, preset[1])?,
        slot6: mains(&r.slot6, preset[2])?,
        min,
        max,
        weights: weights.map(|w| w.unwrap_or(0.0)),
        score_cap: DEFAULT_SCORE_CAP,
        spd_bonus_pct: 0.0,
        derived: DerivedCriteria {
            min: derived_min,
            weights: derived_weights.map(|w| w.unwrap_or(0.0)),
            ..DerivedCriteria::default()
        },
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
        return Err(format!("monster not in the bestiary: {name}"));
    }
    let found: Vec<&Monster> = account
        .monsters
        .iter()
        .filter(|m| masters.contains(&m.master_id))
        .collect();
    if found.is_empty() {
        return Err(format!("{name} is not in the account"));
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
            .ok_or_else(|| format!("no {name} of the account has unit_id {id}")),
        (None, [m]) => Ok(m),
        (None, _) => {
            let list: Vec<String> = found
                .iter()
                .map(|m| {
                    format!(
                        "  unit_id {}: {}, level {}, {}★",
                        m.unit_id,
                        element_name(m.element),
                        m.level,
                        m.stars
                    )
                })
                .collect();
            Err(format!(
                "{name} matches several monsters of the account, set unit_id:\n{}",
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

/// Un monstre d'élément `attacker` (id de l'export) a l'avantage sur un ennemi d'élément `enemy`
/// (nom SWARFARM) : Feu > Vent > Eau > Feu, Lumière et Ténèbres l'un sur l'autre.
fn has_advantage(attacker: u8, enemy: &str) -> bool {
    matches!(
        (element_name(attacker), enemy),
        ("Fire", "Wind")
            | ("Wind", "Water")
            | ("Water", "Fire")
            | ("Light", "Dark")
            | ("Dark", "Light")
    )
}

/// Pourcentage de lead sur `stat` que reçoit un membre d'élément `element` (0 si le lead ne
/// touche pas cette stat ou ne s'applique pas à ce contenu). Seuls PV, ATK, DEF, SPD, CR et CD.
pub fn lead_pct(lead: &Lead, content: Content, element: u8, stat: Sheet) -> f64 {
    let applies = match lead.area.as_str() {
        "General" => true,
        "Dungeon" => content == Content::Dungeon,
        "Arena" => content == Content::Arena,
        "Guild" => content == Content::Guild,
        "Element" => lead.element.as_deref() == Some(element_name(element)),
        _ => false,
    };
    let name = match stat {
        Sheet::Hp => "HP",
        Sheet::Atk => "Attack Power",
        Sheet::Def => "Defense",
        Sheet::Spd => "Attack Speed",
        Sheet::Cr => "Critical Rate",
        Sheet::Cd => "Critical DMG",
        _ => return 0.0,
    };
    if applies && lead.stat == name {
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
