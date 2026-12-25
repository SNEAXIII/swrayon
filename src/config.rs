//! Lecture de `criteria.toml` et résolution des noms contre le bestiaire et le compte. Le
//! résultat, `Config`, ne contient plus que des `unit_id`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bestiary::{Bestiary, Lead};
use crate::combat::{CombatPlan, Target};
use crate::derived::{DEFAULT_TARGET_DEF, DamageSkill, DamageUse, Derived, DerivedCriteria, Foe};
use crate::dungeons::{Dungeons, Floor, Summary};
use crate::export::{Account, Buildings, Monster, Rune, Stat};
use crate::gear;
use crate::search::{BuildCriteria, DmgLinear, GearCriteria};
use crate::skills::{Skills, Var};
use crate::stats::{self, Sheet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Par priorité, avec retour en arrière (`assign::solve_priority`) ; `glouton` en est l'ancien nom.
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

/// Les PV du lanceur pour les formules sur ses PV actuels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HpState {
    /// PV pleins (par défaut).
    Full,
    /// À `TeamEntry::low_hp` % de ses PV max.
    Low,
}

/// PV du lanceur en % de ses PV max avec `hp = "low"`, sans `low_hp` d'équipe.
pub const DEFAULT_LOW_HP: f64 = 30.0;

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
    /// Dans l'ordre du fichier (`assign` trie par priorité).
    pub targets: Vec<ResolvedMonster>,
    /// Speed tunes de toutes les équipes, dans l'ordre du fichier.
    pub speed_tunes: Vec<SpeedTune>,
    /// Dans l'ordre du fichier.
    pub teams: Vec<Team>,
    /// À afficher avant le rapport.
    pub warnings: Vec<String>,
}

/// Une `[[team]]` résolue, pour le simulateur de tours.
#[derive(Debug, Clone, PartialEq)]
pub struct Team {
    pub name: String,
    /// `unit_id` dans l'ordre du TOML : la position à gauche dans le jeu.
    pub members: Vec<u64>,
    /// Les runes et artefacts de l'équipe sont les siens (ADR 0002) : sans exclusivité avec les
    /// autres équipes, ni donneurs, ni coût de retrait.
    pub preset: bool,
    /// SPD du plus rapide ennemi des vagues `before_enemies` : l'équipe doit jouer avant lui,
    /// sinon c'est un cut ; 0 : aucune.
    pub opens: u32,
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

/// Un `[[monster]]` résolu.
#[derive(Debug, Clone)]
pub struct ResolvedMonster {
    pub monster: Monster,
    /// L'équipe de cette cible, index dans `Config::teams` : un monstre a une cible par équipe,
    /// ou une seule sans équipe (`None`).
    pub team: Option<usize>,
    /// Nom du bestiaire.
    pub name: String,
    /// `i64::MAX` si elle n'est pas écrite (permis hors `optimize`).
    pub priority: i64,
    pub rune_mode: RuneMode,
    /// Builds proposés au rapport (`proposals`, 1 par défaut) : le build affecté, puis les
    /// meilleurs dont la paire d'artefacts diffère (`assign::propose`).
    pub proposals: usize,
    /// Critères hors speed tune entre monstres : `spd_bonus_pct` posé, et `min`/`max` de `SPD`
    /// sur la vitesse de combat (le min/max de fiche du TOML plus le bonus et le lead,
    /// `ticks_max` et vitesses fixes compris).
    pub criteria: BuildCriteria,
}

/// « `faster` >= `slower` + `gap` » sur la vitesse de combat.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedTune {
    /// L'équipe qui l'écrit, index dans `Config::teams`.
    pub team: usize,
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
    /// Limite de temps du calcul, en minutes ; absente : sans limite. Passé la limite, le calcul
    /// rend le meilleur trouvé (`search::STOP`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_limit: Option<f64>,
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
            time_limit: None,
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
            // Les tours des vagues donnent les skills de `DMG`.
            || self.teams.iter().any(TeamEntry::has_turns)
    }

    /// Une équipe nomme son donjon.
    pub fn needs_dungeons(&self) -> bool {
        self.teams
            .iter()
            .any(|t| t.dungeon.is_some() || t.has_turns())
    }

    /// Retire le `[[monster]]` n° i. Si plus aucun ne porte son nom, il sort aussi des équipes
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
    /// Une `[[team.wave]]` écrit des tours.
    pub fn has_turns(&self) -> bool {
        self.wave.iter().any(|w| !w.turns.is_empty())
    }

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

/// Un `[[monster]]` du TOML.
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
    /// PV du lanceur pour `DMG` : `"low"` le met à `low_hp` % (formules sur ses PV actuels).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp: Option<HpState>,
    /// PV des cibles pour `DMG` (optimiseur seulement) : `"low"` les met à `low_hp` % de leurs PV
    /// max pour tous les coups (CD d'artefact sur PV hauts ou bas, formules sur leurs PV
    /// actuels) ; absent : PV pleins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_hp: Option<HpState>,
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
    /// `DMG` toujours en coup critique ; sinon la moyenne selon le CR.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assume_crit: bool,
    /// Stats de fiche dont `min`/`max` = l'apport des runes et sets (le « +160 » vert du jeu),
    /// sans la base ni, pour SPD, le bonus du compte et le lead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_runes: Vec<String>,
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
    /// Poids des effets d'artefact qui ne passent ni par la fiche ni par `DMG` (« Life Drain »),
    /// par nom court (`gear::effect_name`) ; 1 = un roll max.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub artifact_weights: BTreeMap<String, f64>,
    /// Nombre de builds proposés au rapport, le build affecté compris ; absent : 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposals: Option<u32>,
}

impl MonsterEntry {
    /// Le runage : celui écrit, sinon celui du phénotype, sinon `optimize`.
    pub fn effective_rune_mode(&self) -> RuneMode {
        self.rune_mode
            .or(self.phenotype.map(|p| p.preset().1))
            .unwrap_or(RuneMode::Optimize)
    }

    /// Un monstre à optimiser sans aucun poids non nul : la configuration est refusée.
    // ponytail: `artifact_weights` ne compte pas ; un monstre noté sur eux seuls est refusé.
    pub fn missing_weights(&self) -> bool {
        self.effective_rune_mode() == RuneMode::Optimize && self.weights.values().all(|&w| w == 0.0)
    }
}

/// Une `[[team]]` du TOML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Les runes et artefacts de l'équipe sont exclusifs en son sein seulement (`true`, par
    /// défaut) ; `false` : un contenu sans preset, exclusif avec les monstres hors équipe et les
    /// autres équipes sans preset.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub preset: bool,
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
    /// L'encaisseur du simulateur de combat : un membre de l'équipe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tank: Option<String>,
    /// Listes de priorités du simulateur, par membre : `["S3 if !def_break", "S2", "S1"]`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub script: BTreeMap<String, Vec<String>>,
    /// PV en % de ses PV max d'un membre avec `hp = "low"` ; absent : 30.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_hp: Option<f64>,
    /// Séquences de tours par vague (`[[team.wave]]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wave: Vec<WaveEntry>,
}

impl Default for TeamEntry {
    /// Une équipe vide, en preset comme à la lecture d'un TOML.
    fn default() -> Self {
        TeamEntry {
            name: String::new(),
            content: Content::default(),
            dungeon: None,
            lead: None,
            members: Vec::new(),
            preset: true,
            speed_tune: Vec::new(),
            enemies: Vec::new(),
            boosts: Vec::new(),
            target: None,
            atk_buff: false,
            after_boss: false,
            tank: None,
            script: BTreeMap::new(),
            low_hp: None,
            wave: Vec::new(),
        }
    }
}

/// Une `[[team.wave]]` du TOML : la séquence de tours d'une vague du simulateur de combat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaveEntry {
    /// Numéro de la vague, à partir de 1.
    pub wave: usize,
    /// La vague doit tomber en un tour (vrai par défaut).
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub one_shot: bool,
    /// L'équipe joue avant tous les ennemis de la vague : sinon, cut pour l'optimiseur.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before_enemies: bool,
    /// Tours : `Prilea S3 -> Kuhn`, ou `Teshar -> Kuhn` (liste de priorités du membre).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<String>,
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

// ponytail: compétence de guilde à +5 % en dur (PV, ATK, DEF), pas lue dans l'export. Les tours
// viennent de l'export (`Account::buildings`), au max sans `deco_list`.
const GUILD_PCT: f64 = 5.0;
/// Sets Fight, Determination et Enhance : +8 % de l'ATK, de la DEF ou des PV de base de chaque
/// allié de l'équipe, par set porté.
pub const TEAM_SET_PCT: f64 = 8.0;

const MISSING_SKILLS: &str = "SWARFARM skills missing: run `swrayon bestiary`";
const MISSING_DUNGEONS: &str = "SWARFARM dungeons missing: run `swrayon bestiary`";

/// Lit un `CriteriaFile` sans le résoudre ; les erreurs sont préfixées du chemin.
pub fn read(path: impl AsRef<std::path::Path>) -> Result<CriteriaFile, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read the criteria {}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: invalid TOML: {e}", path.display()))
}

/// Écrit `file` en TOML. Les champs absents ou vides sont omis, sauf ceux qui changent la
/// relecture : seuil, bonus, mode, `members`, et un `slotN = []` (il remplace le phénotype).
pub fn write(path: impl AsRef<std::path::Path>, file: &CriteriaFile) -> Result<(), String> {
    let path = path.as_ref();
    let text =
        toml::to_string(file).map_err(|e| format!("Cannot convert the criteria to TOML: {e}"))?;
    std::fs::write(path, text)
        .map_err(|e| format!("Cannot write the criteria {}: {e}", path.display()))
}

/// Sans skills ni donjons : un `DMG`, un `skill` ou un `dungeon` y est refusé faute de cache.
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
    let (base, picked) = resolve_monsters(raw, account, bestiary, skills, &excluded)?;
    let fixed = monster_fixed_speeds(raw)?;
    let resolved = resolve_teams(raw, bestiary, dungeons, &base)?;

    let mut warnings = Vec::new();
    // Le plan de chaque équipe qui écrit des tours : ils donnent les uses de `DMG`.
    let mut plans = Vec::with_capacity(raw.teams.len());
    for t in &raw.teams {
        let floor = t
            .dungeon
            .as_deref()
            .and_then(|n| dungeons.and_then(|d| d.floor(n)));
        plans.push(match floor {
            Some(f) if t.has_turns() => Some((crate::combat::plan(t, Some(f), &t.members)?, f)),
            _ => None,
        });
    }
    // Une cible par (équipe, monstre) : le contexte de l'équipe de la copie, et les vitesses
    // fixes des `[[monster]]` (communes à toutes ses copies) avec celles de l'équipe.
    let mut targets = Vec::with_capacity(resolved.copies.len());
    let mut has_dungeon = vec![false; raw.monsters.len()];
    for copy in resolved.copies {
        let (i, mut t) = (copy.raw, copy.target);
        let r = &raw.monsters[i];
        let ti = t.team;
        let team = ti.map(|ti| (&raw.teams[ti], resolved.summaries[ti].as_ref()));
        let turns = ti.and_then(|ti| {
            let (plan, floor) = plans[ti].as_ref()?;
            let member = raw.teams[ti]
                .members
                .iter()
                .position(|n| n.trim().eq_ignore_ascii_case(r.name.trim()))?;
            Some(Turns {
                plan,
                floor,
                member,
            })
        });
        let damage = DamageCtx {
            picked: picked[i].as_ref(),
            skills,
            turns,
        };
        let caps = Caps {
            lead_cr: copy.lead_cr,
            acc_passive: copy.acc_passive,
        };
        apply_team_context(&mut t, r, team, caps, damage, &mut warnings);
        let own = fixed.iter().filter(|(j, _)| *j == i).map(|(_, v)| *v);
        for speed in own.chain(copy.fixed) {
            tighten_min(&mut t.criteria, speed);
        }
        has_dungeon[i] |= t.criteria.derived.crit_capped;
        targets.push(t);
    }
    // cap_acc ne vaut qu'avec un donjon : un avertissement si aucune équipe du monstre n'en a.
    for (r, _) in raw
        .monsters
        .iter()
        .zip(&has_dungeon)
        .filter(|(r, has)| r.cap_acc && !**has)
    {
        warnings.push(format!(
            "{}: cap_acc needs a [[team]] with a dungeon (enemy RES): no effect",
            r.name
        ));
    }
    // En dernier : skill, cible, % et bonus de vitesse sont posés. L'équipement en place sert
    // au build actuel (`current`) et à la linéarisation de `DMG` ; la recherche choisit le sien.
    for t in &mut targets {
        let c = &mut t.criteria;
        let equipped: Vec<_> = account
            .runes
            .iter()
            .filter(|r| r.owner == Some(t.monster.unit_id))
            .collect();
        let loadout = gear::equipped(account, t.monster.unit_id);
        c.gear.archetype = bestiary.archetype(t.monster.master_id);
        c.derived.gear = gear::GearEffects::of(&t.monster, &loadout);
        c.derived.set_without(&t.monster, c.spd_bonus_pct);
        dmg_weights(c, &t.monster, &equipped, &loadout);
    }

    Ok(Config {
        threshold: raw.min_upgrade,
        mode: raw.mode,
        excluded,
        targets,
        speed_tunes: resolved.speed_tunes,
        teams: resolved.teams,
        warnings,
    })
}

/// Le slot et le skill de `DMG` d'un monstre, s'il en a besoin.
type PickedSkill = Option<(u8, DamageSkill)>;

/// Chaque `[[monster]]` retrouvé dans le compte, avec ses critères propres (sans équipe), et le
/// skill de son `DMG` (slot compris), dont `apply_team_context` fait les uses.
fn resolve_monsters(
    raw: &CriteriaFile,
    account: &Account,
    bestiary: &Bestiary,
    skills: Option<&Skills>,
    excluded: &[u64],
) -> Result<(Vec<ResolvedMonster>, Vec<PickedSkill>), String> {
    let mut targets = Vec::with_capacity(raw.monsters.len());
    let mut picked = Vec::with_capacity(raw.monsters.len());
    for r in &raw.monsters {
        let monster = find_monster(&r.name, r.unit_id, account, bestiary)?.clone();
        if excluded.contains(&monster.unit_id) {
            return Err(format!("{} is both excluded and to be runed", r.name));
        }
        if targets
            .iter()
            .any(|t: &ResolvedMonster| t.monster.unit_id == monster.unit_id)
        {
            return Err(format!("{} is declared twice in [[monster]]", r.name));
        }
        let ctx = |e: String| format!("[[monster]] {}: {e}", r.name);
        let rune_mode = r.effective_rune_mode();
        let priority = match (r.priority, rune_mode) {
            (Some(p), _) => p,
            (None, RuneMode::Optimize) => {
                return Err(ctx(
                    "missing priority (required with rune_mode optimize)".into()
                ));
            }
            (None, _) => i64::MAX,
        };
        if r.missing_weights() {
            return Err(ctx("no weight (write at least one in `weights`)".into()));
        }
        let proposals = match r.proposals {
            None => 1,
            Some(0) => return Err(ctx("proposals must be at least 1".into())),
            Some(n) => n as usize,
        };
        let mut criteria = criteria(r).map_err(ctx)?;
        for name in &r.from_runes {
            let f = Sheet::from_name(name)
                .ok_or_else(|| ctx(format!("from_runes: {}", Sheet::unknown(name))))?;
            for b in [&mut criteria.min[f], &mut criteria.max[f]] {
                *b = b.map(|v| v + monster.base[f]);
            }
        }
        let d = &mut criteria.derived;
        picked.push(damage_skill(r, &monster, d, skills).map_err(ctx)?);
        d.low_hp = (r.hp == Some(HpState::Low)).then_some(DEFAULT_LOW_HP);
        d.target_low_hp = (r.target_hp == Some(HpState::Low)).then_some(DEFAULT_LOW_HP);
        let max = Buildings::max();
        let towers = account.buildings.as_ref().unwrap_or(&max);
        d.combat_pct = [
            towers.hp_pct() + GUILD_PCT,
            towers.atk_pct(element_name(monster.element)) + GUILD_PCT,
            towers.def_pct() + GUILD_PCT,
        ];
        d.cd_points = towers.cd_points();
        d.assume_crit = r.assume_crit;
        d.ehp_combat = raw.ehp_combat;
        targets.push(ResolvedMonster {
            name: bestiary
                .name(monster.master_id)
                .unwrap_or(&r.name)
                .to_string(),
            monster,
            team: None,
            priority,
            rune_mode,
            proposals,
            criteria: BuildCriteria {
                spd_bonus_pct: raw.speed_bonus,
                ..criteria
            },
        });
    }
    Ok((targets, picked))
}

/// Les vitesses fixes des `[[monster]]` (« Pyro >= 170 ») : (index dans `raw.monsters`, vitesse
/// de combat). Posées en dernier, après la conversion des min/max de fiche.
fn monster_fixed_speeds(raw: &CriteriaFile) -> Result<Vec<(usize, f64)>, String> {
    let mut fixed = Vec::new();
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
    Ok(fixed)
}

/// Une cible (équipe, monstre) avant `apply_team_context`.
struct TeamCopy {
    /// Index dans `raw.monsters`.
    raw: usize,
    target: ResolvedMonster,
    /// Lead CR reçu, pour `cap_crit`.
    lead_cr: f64,
    /// Précision donnée par un passif de l'équipe (`passive_accuracy`), pour `cap_acc`.
    acc_passive: f64,
    /// Vitesses de combat fixes écrites dans les speed tunes de son équipe.
    fixed: Vec<f64>,
}

/// Les `[[team]]` résolues, et ce qu'elles apportent à chaque `[[monster]]`.
struct ResolvedTeams {
    teams: Vec<Team>,
    speed_tunes: Vec<SpeedTune>,
    /// Une cible par (équipe, monstre), une seule sans équipe pour un monstre sans équipe : dans
    /// l'ordre des `[[monster]]`, puis des équipes.
    copies: Vec<TeamCopy>,
    /// Le donjon de chaque équipe, résumé.
    summaries: Vec<Option<Summary>>,
}

/// Résout les équipes : membres, lead, sets d'équipe et buff ATK (posés dans les critères de la
/// copie de chaque membre), speed tunes, boosts et ennemis. Un monstre a une copie par équipe ;
/// seules deux équipes sans preset ne peuvent pas le partager.
fn resolve_teams(
    raw: &CriteriaFile,
    bestiary: &Bestiary,
    dungeons: Option<&Dungeons>,
    base: &[ResolvedMonster],
) -> Result<ResolvedTeams, String> {
    let mut teams = Vec::with_capacity(raw.teams.len());
    let mut speed_tunes = Vec::new();
    let mut summaries = Vec::with_capacity(raw.teams.len());
    // Les cibles, en parallèle : (index dans `raw.monsters`, lead CR, vitesses fixes).
    let mut targets: Vec<ResolvedMonster> = Vec::new();
    let mut origin: Vec<usize> = Vec::new();
    let mut lead_cr: Vec<f64> = Vec::new();
    let mut acc_passive: Vec<f64> = Vec::new();
    let mut fixed: Vec<Vec<f64>> = Vec::new();
    // Par équipe : ses cibles (dans l'ordre des membres) et son lead.
    let mut groups: Vec<(Vec<usize>, Option<usize>)> = Vec::with_capacity(raw.teams.len());
    // L'équipe sans preset de chaque monstre, et les monstres d'une équipe.
    let mut physical: Vec<Option<usize>> = vec![None; base.len()];
    let mut in_team = vec![false; base.len()];
    for (ti, r) in raw.teams.iter().enumerate() {
        let ctx = |e: String| format!("[[team]] {}: {e}", r.name);
        let summary = dungeon_summary(r, dungeons).map_err(ctx)?;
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
        let mut members: Vec<usize> = Vec::new();
        for name in &r.members {
            let i = member(name)?;
            let other = if members.contains(&i) {
                Some(ti)
            } else if r.preset {
                None
            } else {
                physical[i]
            };
            if let Some(other) = other {
                return Err(ctx(format!(
                    "{name} already belongs to team {}",
                    raw.teams[other].name
                )));
            }
            if !r.preset {
                physical[i] = Some(ti);
            }
            in_team[i] = true;
            members.push(i);
        }
        // Les copies de l'équipe se suivent : l'indice d'un membre dans `members` donne la sienne.
        let first = targets.len();
        for &i in &members {
            targets.push(ResolvedMonster {
                team: Some(ti),
                ..base[i].clone()
            });
            origin.push(i);
            lead_cr.push(0.0);
            acc_passive.push(0.0);
            fixed.push(Vec::new());
        }
        let copy = |i: usize| first + members.iter().position(|&x| x == i).unwrap_or(0);
        let in_members = |name: &str| {
            let i = member(name)?;
            if members.contains(&i) {
                Ok(i)
            } else {
                Err(ctx(format!("{name} is not a member of the team")))
            }
        };
        let lead = r.lead.as_deref().map(in_members).transpose()?.map(copy);
        groups.push(((first..targets.len()).collect(), lead));

        for text in &r.speed_tune {
            let (a, b, gap) = parse_speed_tune(text).ok_or_else(|| {
                ctx(format!(
                    "unreadable speed tune \"{text}\" (expected: \"A >= B\" or \"A >= B + 3\")"
                ))
            })?;
            let a = in_members(a)?;
            if let Some(speed) = fixed_speed(b, gap.unwrap_or(0)) {
                fixed[copy(a)].push(speed);
                continue;
            }
            let b = in_members(b)?;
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
                team: ti,
                faster: base[a].monster.unit_id,
                slower: base[b].monster.unit_id,
                gap: gap as f64,
            });
        }

        let unit = |i: usize| base[i].monster.unit_id;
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
                Some(unit(in_members(b)?))
            };
            boosts.push(Boost {
                booster: unit(in_members(a)?),
                target,
            });
        }
        teams.push(Team {
            name: r.name.clone(),
            members: members.iter().map(|&i| unit(i)).collect(),
            preset: r.preset,
            opens: opens(r, dungeons),
            enemies: team_enemies(r, summary.as_ref()),
            boosts,
        });
        summaries.push(summary);
    }

    // Sets d'équipe, buff ATK et lead de chaque équipe. Chaque lead de raid s'applique aux copies de
    // tous les membres des équipes `raid`.
    // ponytail: même un lead d'une autre équipe de raid, que la copie soit ou non de son équipe.
    let raid: Vec<usize> = groups
        .iter()
        .zip(&raw.teams)
        .filter(|(_, t)| t.content == Content::Raid)
        .flat_map(|((copies, _), _)| copies.iter().copied())
        .collect();
    for ((copies, lead), r) in groups.iter().zip(&raw.teams) {
        apply_team_sets(r, copies, &mut targets);
        passive_accuracy(copies, &targets, &mut acc_passive);
        if let Some(&l) = lead.as_ref() {
            let led = if r.content == Content::Raid {
                &raid
            } else {
                copies
            };
            apply_lead(r.content, bestiary, l, led, &mut targets, &mut lead_cr);
        }
    }

    let mut copies: Vec<TeamCopy> = targets
        .into_iter()
        .zip(origin)
        .zip(lead_cr)
        .zip(acc_passive)
        .zip(fixed)
        .map(
            |((((target, raw), lead_cr), acc_passive), fixed)| TeamCopy {
                raw,
                target,
                lead_cr,
                acc_passive,
                fixed,
            },
        )
        .collect();
    // Un monstre hors de toute équipe garde une cible sans équipe.
    for (i, t) in base.iter().enumerate() {
        if !in_team[i] {
            copies.push(TeamCopy {
                raw: i,
                target: t.clone(),
                lead_cr: 0.0,
                acc_passive: 0.0,
                fixed: Vec::new(),
            });
        }
    }
    copies.sort_by_key(|c| (c.raw, c.target.team));
    Ok(ResolvedTeams {
        teams,
        speed_tunes,
        copies,
        summaries,
    })
}

/// SPD du plus rapide ennemi des vagues `before_enemies` de l'équipe, 0 sans elles ou sans donjon
/// connu (`dungeon_summary` le signale).
fn opens(r: &TeamEntry, dungeons: Option<&Dungeons>) -> u32 {
    let Some(floor) = dungeons
        .zip(r.dungeon.as_deref())
        .and_then(|(d, n)| d.floor(n))
    else {
        return 0;
    };
    r.wave
        .iter()
        .filter(|w| w.before_enemies)
        .filter_map(|w| floor.waves.get(w.wave.checked_sub(1)?))
        .flatten()
        .map(|e| e.spd)
        .max()
        .unwrap_or(0)
}

/// Le donjon de l'équipe, résumé ; `None` sans donjon.
fn dungeon_summary(r: &TeamEntry, dungeons: Option<&Dungeons>) -> Result<Option<Summary>, String> {
    let Some(name) = r.dungeon.as_deref() else {
        return Ok(None);
    };
    let floor = dungeons
        .ok_or(MISSING_DUNGEONS)?
        .floor(name)
        .ok_or_else(|| format!("unknown dungeon: {name} (format: \"Giant's Keep B12\")"))?;
    floor
        .summary()
        .map(Some)
        .ok_or_else(|| format!("dungeon {name} has no boss"))
}

/// Les sets d'équipe et l'index de `combat_pct` qu'ils montent (PV, ATK, DEF) : Enhance, Fight,
/// Determination, +8 % de la base par set à chaque membre de l'équipe.
pub const TEAM_SETS: [(u8, usize); 3] = [
    (stats::ENHANCE, 0),
    (stats::FIGHT, 1),
    (stats::DETERMINATION, 2),
];

/// Le % de base que des sets d'équipe donnent à chaque membre : `sets`, les sets activés de
/// chaque membre (un id par activation, comme `stats::active_sets`).
pub fn team_sets_pct<'a>(sets: impl IntoIterator<Item = &'a [u8]>) -> [f64; 3] {
    let mut pct = [0.0; 3];
    for member in sets {
        for (set, k) in TEAM_SETS {
            pct[k] += TEAM_SET_PCT * member.iter().filter(|&&s| s == set).count() as f64;
        }
    }
    pct
}

/// Les sets d'équipe que les critères `sets` imposent à coup sûr : pour chaque set, la
/// combinaison qui en a le moins (un id par activation).
pub fn imposed_team_sets(sets: &[Vec<u8>]) -> Vec<u8> {
    TEAM_SETS
        .iter()
        .flat_map(|&(set, _)| {
            let n = sets
                .iter()
                .map(|combo| combo.iter().filter(|&&s| s == set).count())
                .min()
                .unwrap_or(0);
            std::iter::repeat_n(set, n)
        })
        .collect()
}

/// Sets d'équipe imposés par les critères des membres (la combinaison qui en a le moins), par
/// set à chaque membre de l'équipe : Fight +8 % de l'ATK de base, Determination +8 % de la DEF,
/// Enhance +8 % des PV. Un set d'équipe porté sans être demandé n'est pas compté ici ; le
/// simulateur de combat compte les sets portés (`combat::fighters`). Le buff ATK de l'équipe
/// aussi.
fn apply_team_sets(r: &TeamEntry, members: &[usize], targets: &mut [ResolvedMonster]) {
    let imposed: Vec<Vec<u8>> = members
        .iter()
        .map(|&i| imposed_team_sets(&targets[i].criteria.sets))
        .collect();
    let pct = team_sets_pct(imposed.iter().map(Vec::as_slice));
    for &i in members {
        let d = &mut targets[i].criteria.derived;
        for (p, add) in d.combat_pct.iter_mut().zip(pct) {
            *p += add;
        }
        d.atk_buff |= r.atk_buff;
    }
}

/// Précision du passif *Precision* de Shaina (Chakram Dancer Feu), vérifiée le 2026-12-13
/// (SWARFARM, sw-database, summonerswarskyarena.info) : +25 % pour elle et pour chaque Boomerang
/// Warrior de son équipe, tout le combat. Elle s'ajoute à la précision de la fiche avant le jet
/// de résistance.
pub const PRECISION_ACC: f64 = 25.0;

/// Shaina, éveillée ou non : famille 219 (Chakram Dancer), élément 2 (Feu) dans le `master_id`.
fn is_shaina(master_id: u32) -> bool {
    master_id / 100 == 219 && master_id % 10 == 2
}

/// Famille 220 : Boomerang Warrior (Sabrina 22011).
fn is_boomerang_warrior(master_id: u32) -> bool {
    master_id / 100 == 220
}

/// La précision que les passifs d'une équipe (les `master_id` de ses membres) donnent à chacun
/// (une Shaina de plus ne cumule pas) ; 0 sans passif. Aussi lue par le simulateur de combat.
// ponytail: table écrite à la main, Shaina seule ; les autres passifs de précision ne sont pas
// lus (SWARFARM ne donne pas leur portée sous une forme exploitable).
pub fn precision_accuracy(master_ids: &[u32]) -> Vec<f64> {
    let shaina = master_ids.iter().any(|&id| is_shaina(id));
    master_ids
        .iter()
        .map(|&id| {
            if shaina && (is_shaina(id) || is_boomerang_warrior(id)) {
                PRECISION_ACC
            } else {
                0.0
            }
        })
        .collect()
}

/// La précision des passifs des membres `copies` d'une équipe, dans `acc`.
fn passive_accuracy(copies: &[usize], targets: &[ResolvedMonster], acc: &mut [f64]) {
    let ids: Vec<u32> = copies
        .iter()
        .map(|&i| targets[i].monster.master_id)
        .collect();
    for (&i, a) in copies.iter().zip(precision_accuracy(&ids)) {
        acc[i] = acc[i].max(a);
    }
}

/// Le lead du monstre n° `lead` sur les monstres `led` : bonus de vitesse, % de combat, CD, et
/// CR (dans `lead_cr`, pour `cap_crit`).
fn apply_lead(
    content: Content,
    bestiary: &Bestiary,
    lead: usize,
    led: &[usize],
    targets: &mut [ResolvedMonster],
    lead_cr: &mut [f64],
) {
    let Some(skill) = bestiary.lead(targets[lead].monster.master_id) else {
        return;
    };
    for &i in led {
        let element = targets[i].monster.element;
        let pct = |f| lead_pct(skill, content, element, f);
        let c = &mut targets[i].criteria;
        c.spd_bonus_pct += pct(Sheet::Spd);
        for (p, f) in c
            .derived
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

/// Les vitesses de combat des ennemis à simuler. Un `enemies` écrit l'emporte sur le donjon.
fn team_enemies(r: &TeamEntry, summary: Option<&Summary>) -> Vec<u32> {
    match summary {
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
    }
}

/// Ce que l'équipe donne à une copie pour ses caps : lead CR (`cap_crit`) et précision d'un
/// passif (`cap_acc`).
#[derive(Clone, Copy)]
struct Caps {
    lead_cr: f64,
    acc_passive: f64,
}

/// Ce qui dépend de l'équipe d'un `[[monster]]`, une fois son bonus de vitesse connu : min/max
/// SPD du TOML passés sur la vitesse de combat, `ticks_max`, « joue après le boss », cible des
/// dégâts, et caps ACC/CR du donjon.
fn apply_team_context(
    t: &mut ResolvedMonster,
    r: &MonsterEntry,
    team: Option<(&TeamEntry, Option<&Summary>)>,
    caps: Caps,
    damage: DamageCtx,
    warnings: &mut Vec<String>,
) {
    let Caps {
        lead_cr,
        acc_passive,
    } = caps;
    // Le monstre dans les avertissements : précisé par son équipe, une copie par équipe.
    let who = match team {
        Some((e, _)) => format!("{} [{}]", r.name, e.name),
        None => r.name.clone(),
    };
    let c = &mut t.criteria;
    let bonus = t.monster.base[Sheet::Spd] * c.spd_bonus_pct / 100.0;
    c.min[Sheet::Spd] = c.min[Sheet::Spd].map(|v| v + bonus);
    // Une fiche à v joue à ceil(v + bonus) : le maximum se lit en vitesse de combat arrondie
    // vers le haut, sinon min = max (une vitesse exacte) se croiserait (158,3 → 158 < 159).
    c.max[Sheet::Spd] = c.max[Sheet::Spd].map(|v| stats::ceil_speed(v + bonus));
    if let Some(n) = r.ticks_max {
        tighten_min(c, stats::min_speed_for_ticks(n) as f64);
    }

    // Cible des dégâts : la `target` de l'équipe, sinon le boss de son donjon.
    let summary = team.and_then(|(_, s)| s);
    let boss = summary.map(|s| &s.boss);
    let target = team.and_then(|(e, _)| e.target.as_ref());
    if let (Some(b), Some((e, _))) = (boss, team)
        && e.after_boss
    {
        tighten_max(c, f64::from(b.spd) - 1.0);
    }
    let d = &mut c.derived;
    if let Some((e, _)) = team {
        let team_low = |low: f64| e.low_hp.map_or(low, |p| p.clamp(0.0, 100.0));
        d.low_hp = d.low_hp.map(team_low);
        d.target_low_hp = d.target_low_hp.map(team_low);
    }
    if let Some((_, skill)) = damage.picked {
        // Sans tour de dégâts : le skill contre le boss, ou la cible écrite (neutre).
        let mut foe = Foe::unknown();
        if let Some(b) = boss {
            foe = Foe {
                hp: f64::from(b.hp),
                def: f64::from(b.def),
                element: b.element.clone(),
                spd: f64::from(b.spd),
            };
        }
        if let Some(target) = target {
            (foe.hp, foe.def) = (target.hp, target.def.unwrap_or(DEFAULT_TARGET_DEF));
            foe.element.clear();
        }
        let from_turns = damage.uses(&t.monster, warnings);
        d.uses = if from_turns.is_empty() {
            vec![DamageUse {
                skill: skill.clone(),
                casts: 1,
                foes: vec![foe],
            }]
        } else {
            if r.skill.is_some() {
                warnings.push(format!(
                    "{who}: skill is ignored, the turns of the waves decide its DMG"
                ));
            }
            from_turns
        };
    }
    // Un boss sans PV connus (Rift Raid R5) compte comme pas de boss.
    if boss.is_none_or(|b| b.hp == 0)
        && target.is_none()
        && let [u] = &d.uses[..]
        && u.skill.formula.vars().contains(&Var::TargetHp)
    {
        warnings.push(format!(
            "{who}: skill {} hits the target's max HP, unknown without a dungeon or a team \
             target: it counts as 0 in DMG",
            u.skill.slot
        ));
    }
    d.crit_capped = summary.is_some();
    d.lead_cr = lead_cr;
    match summary {
        None => {
            // Sans donjon (raid, arène…) : crit contre une cible neutre, lead CR seul.
            if r.cap_crit {
                cap_stat(c, Sheet::Cr, (100.0 - lead_cr).max(0.0));
            }
            // cap_acc sans donjon : `resolve` avertit s'il n'y a aucune copie avec donjon.
        }
        Some(s) => {
            // Les ennemis visés : le boss seul, ou tous ceux du donjon.
            let (max_res, elements) = if r.cap_boss {
                (s.boss.res, std::slice::from_ref(&s.boss.element))
            } else {
                (s.max_res, &s.elements[..])
            };
            if r.cap_acc {
                // La précision d'un passif (Shaina) s'ajoute à la fiche : les runes en portent
                // d'autant moins.
                let res = f64::from(max_res);
                cap_stat(c, Sheet::Acc, (res - 15.0 - acc_passive).max(0.0));
                c.derived.boss_res = Some(res);
                c.derived.acc_passive = acc_passive;
            }
            if r.cap_crit {
                // Le pire ennemi : +15 seulement avec l'avantage sur tous ; le désavantage
                // n'est pas compté. Cristaux et tours (Pure, neutres pour tous) ne comptent pas.
                let mut elements = elements.iter().filter(|e| *e != "Pure").peekable();
                let advantage = elements.peek().is_some()
                    && elements.all(|e| has_advantage(t.monster.element, e));
                let bonus = lead_cr + if advantage { 15.0 } else { 0.0 };
                cap_stat(c, Sheet::Cr, (100.0 - bonus).max(0.0));
            }
        }
    }
}

/// Les tours d'un membre dans le plan de son équipe.
#[derive(Clone, Copy)]
struct Turns<'a> {
    plan: &'a CombatPlan,
    floor: &'a Floor,
    /// Indice du membre dans l'équipe.
    member: usize,
}

/// Ce qui fait les uses de `DMG` d'un monstre, hors cible par défaut.
struct DamageCtx<'a> {
    /// Son skill de `DMG` : il en a un si un critère ou `skill` le demande.
    picked: Option<&'a (u8, DamageSkill)>,
    skills: Option<&'a Skills>,
    turns: Option<Turns<'a>>,
}

impl DamageCtx<'_> {
    /// Les uses des tours du membre ; vide sans tour de dégâts. Un skill qui ne fait pas de
    /// dégâts (soin, buff) ne compte pas ; une formule refusée est signalée.
    fn uses(&self, m: &Monster, warnings: &mut Vec<String>) -> Vec<DamageUse> {
        let (Some(turns), Some(skills)) = (self.turns, self.skills) else {
            return Vec::new();
        };
        let own: Vec<_> = m
            .skills
            .iter()
            .filter_map(|&(id, _)| skills.get(id))
            // ponytail: les passifs (Tempest de Teshar) ne comptent pas dans `DMG` : l'objectif
            // sous-estime ces monstres ; le simulateur et la contrainte de kill les jouent.
            .filter(|s| !s.passive)
            .collect();
        let skill_of = |slot: u8| own.iter().find(|s| u8::try_from(s.slot) == Ok(slot));
        let has_damage = |slot: u8| skill_of(slot).is_some_and(|s| s.formula().is_ok());
        let mut uses: Vec<(u8, DamageUse)> = Vec::new();
        for wave in &turns.plan.waves {
            let Some(sequence) = &wave.sequence else {
                continue;
            };
            let enemies = &turns.floor.waves[wave.wave - 1];
            for turn in sequence.iter().filter(|t| t.actor == turns.member) {
                // ponytail: sans slot écrit, la première priorité qui a une formule de dégâts,
                // sans cooldown ni condition (`if def_break`) ; pas de liste : pas de dégâts.
                let slot = turn.slot.or_else(|| {
                    turns.plan.priorities[turns.member]
                        .iter()
                        .map(|p| p.slot)
                        .find(|&s| has_damage(s))
                });
                let Some(skill) = slot.and_then(skill_of) else {
                    continue;
                };
                let slot = slot.unwrap_or(0);
                let skill = match DamageSkill::new(skill, m) {
                    Ok(s) => s,
                    Err(e) => {
                        // ponytail: un skill sans formule (soin, buff) n'inflige rien, sans bruit ;
                        // une formule refusée est signalée et son tour ne compte pas.
                        if skill.formula().is_ok() {
                            let w = format!(
                                "{}: skill {slot} ({}) rejected in the turns: {e}",
                                turns.floor.name, skill.name
                            );
                            if !warnings.contains(&w) {
                                warnings.push(w);
                            }
                        }
                        continue;
                    }
                };
                let foes: Vec<Foe> = match turn.target {
                    // ponytail: un tour sur un allié (soin, buff) ne compte aucun dégât.
                    Target::Ally(_) => continue,
                    Target::Enemy(i) if !skill.aoe => {
                        enemies.get(i).map(foe_of).into_iter().collect()
                    }
                    Target::Enemy(_) => enemies.iter().map(foe_of).collect(),
                };
                match uses.iter_mut().find(|(s, u)| *s == slot && u.foes == foes) {
                    Some((_, u)) => u.casts += 1,
                    None => uses.push((
                        slot,
                        DamageUse {
                            skill,
                            casts: 1,
                            foes,
                        },
                    )),
                }
            }
        }
        uses.into_iter().map(|(_, u)| u).collect()
    }
}

fn foe_of(e: &crate::dungeons::Enemy) -> Foe {
    Foe {
        hp: f64::from(e.hp),
        def: f64::from(e.def),
        element: e.element.clone(),
        spd: f64::from(e.spd),
    }
}

/// Un poids `DMG` devient des poids de fiche : chaque stat pèse ce qu'un roll d'elle ajoute au
/// `DMG` du build actuel, la plus utile prenant le poids entier. Un skill sur les PV max de la
/// cible pondère donc surtout `CD`. Linéaire, donc aussi rapide que des poids écrits ; le min
/// `DMG` reste exact. Le même point de linéarisation (`DmgLinear`) donne la valeur des effets
/// d'artefact et du DMG% de relique : leur gain relatif de `DMG`, à la même échelle.
fn dmg_weights(c: &mut BuildCriteria, m: &Monster, worn: &[&Rune], loadout: &gear::Loadout) {
    let w = std::mem::take(&mut c.derived.weights[Derived::Dmg as usize]);
    let dmg = |f: &stats::Stats| {
        c.derived
            .values(m, f, stats::combat_speed(m, f, c.spd_bonus_pct))[0]
    };
    let mut sheet = c.derived.gear.apply(stats::sheet_stats(m, worn, None));
    // Le build aura au moins le CR minimum (`cap_crit`) : sous lui, un monstre de donjon ne
    // crite jamais et le CD ne vaudrait rien.
    if let Some(cr) = c.min[Sheet::Cr] {
        sheet[Sheet::Cr] = sheet[Sheet::Cr].max(cr);
    }
    // ponytail: linéarisé au build actuel, même nu : l'ATK y vaut plus, relativement au CD,
    // que sur un build fini.
    let v0 = dmg(&sheet);
    if w == 0.0 || v0 <= 0.0 {
        return;
    }
    let gains = [
        Sheet::Hp,
        Sheet::Atk,
        Sheet::Def,
        Sheet::Spd,
        Sheet::Cr,
        Sheet::Cd,
    ]
    .map(|f| {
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
    if best <= 0.0 {
        return;
    }
    for (f, g) in gains {
        c.weights[f] += w * g / best;
    }
    // ponytail: effets d'artefact et DMG% de relique linéarisés au build actuel, comme les poids
    // de fiche ; loin de lui, leur part dans le poids `DMG` n'est plus juste.
    // Les effets d'artefacts en place sans l'artefact de chaque slot.
    let without = [1u8, 2].map(|slot| {
        let mut rest = *loadout;
        for a in &mut rest.artifacts {
            if a.is_some_and(|a| a.slot == slot) {
                *a = None;
            }
        }
        gear::DmgMods::of(&rest)
    });
    c.gear.dmg = Some(DmgLinear {
        sheet,
        speed: stats::combat_speed(m, &sheet, c.spd_bonus_pct),
        mods: c.derived.gear.mods,
        without,
        relic: c.derived.gear.relic,
        scale: w / best,
    });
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

pub fn tighten_min(c: &mut BuildCriteria, v: f64) {
    raise_min(&mut c.min[Sheet::Spd], v);
}

fn raise_min(min: &mut Option<f64>, v: f64) {
    *min = Some(min.map_or(v, |m| m.max(v)));
}

pub fn tighten_max(c: &mut BuildCriteria, v: f64) {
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
fn cap_stat(c: &mut BuildCriteria, f: Sheet, v: f64) {
    raise_min(&mut c.min[f], v);
    c.score_cap[f] = Some(c.min[f].unwrap_or(v));
    if c.weights[f] <= 0.0 {
        c.weights[f] = 1.0;
    }
}

fn criteria(r: &MonsterEntry) -> Result<BuildCriteria, String> {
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
    let mut named = Vec::new();
    for (name, &w) in &r.artifact_weights {
        let unknown = || {
            format!(
                "artifact_weights: unknown effect {name} (expected: {})",
                gear::effect_names().join(", ")
            )
        };
        let id = gear::effect_id(name).ok_or_else(unknown)?;
        let roll = gear::max_roll(id)
            .ok_or_else(|| format!("artifact_weights: no max roll known for {name}"))?;
        named.push((id, w / roll));
    }
    Ok(BuildCriteria {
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
        gear: GearCriteria {
            named,
            ..GearCriteria::default()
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
    element_beats(element_name(attacker), enemy)
}

/// `attacker` a l'avantage d'élément sur `defender` (noms SWARFARM) : Feu > Vent > Eau > Feu,
/// Lumière et Ténèbres l'un sur l'autre ; Pure et les noms inconnus sont neutres.
pub fn element_beats(attacker: &str, defender: &str) -> bool {
    matches!(
        (attacker, defender),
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
