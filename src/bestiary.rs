//! Bestiaire SWARFARM mis en cache dans `data/bestiary.json` : nom, élément, lead et icône par
//! monstre.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::search::PROGRESS;

pub const URL: &str = "https://swarfarm.com/api/v2/monsters/";

/// Nom et élément de chaque monstre par clé SWARFARM, pour les ennemis des donjons.
pub type Names = HashMap<u32, (String, String)>;

/// Les skills de chaque monstre par clé SWARFARM, en clés SWARFARM de skill (`Skill::id`).
pub type MonsterSkills = HashMap<u32, Vec<u32>>;

/// Lead tel que donné par SWARFARM (`stat` vaut par exemple `"Attack Speed"`, `area`
/// `General`, `Dungeon`, `Arena`, `Guild` ou `Element`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lead {
    #[serde(alias = "attribute")]
    pub stat: String,
    pub amount: f64,
    pub area: String,
    pub element: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub com2us_id: u32,
    pub name: String,
    pub element: String,
    #[serde(alias = "leader_skill")]
    pub lead: Option<Lead>,
    /// Icône SWARFARM (`unit_icon_….png`) ; vide dans un cache d'avant les icônes.
    #[serde(default)]
    pub image_filename: String,
    /// Archétype SWARFARM (`Attack`, `Defense`, `HP`, `Support`, `Material`…, lu sans tenir compte
    /// de la casse) ; vide
    /// dans un cache d'avant les archétypes.
    #[serde(default)]
    pub archetype: String,
}

// ponytail: recherche linéaire sur ~3 000 entrées, une HashMap si ça compte un jour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Bestiary(pub Vec<Entry>);

/// Une entrée de `/api/v2/monsters/` avec sa clé SWARFARM (`id`), que les niveaux de donjon
/// utilisent à la place de l'id com2us.
#[derive(Deserialize)]
struct ApiEntry {
    id: u32,
    #[serde(default)]
    skills: Vec<u32>,
    #[serde(flatten)]
    entry: Entry,
}

impl Bestiary {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        load_json(path, "Bestiary")
    }

    /// Parcourt toutes les pages de l'API SWARFARM (le lead y est déjà détaillé). Renvoie aussi
    /// le nom, l'élément et les skills de chaque monstre par clé SWARFARM, pour les ennemis des
    /// donjons.
    pub fn download() -> Result<(Self, Names, MonsterSkills), String> {
        let api: Vec<ApiEntry> = fetch_all(URL)?;
        let names = api
            .iter()
            .map(|a| (a.id, (a.entry.name.clone(), a.entry.element.clone())))
            .collect();
        let skills = api.iter().map(|a| (a.id, a.skills.clone())).collect();
        Ok((
            Self(api.into_iter().map(|a| a.entry).collect()),
            names,
            skills,
        ))
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), String> {
        save_json(self, path)
    }

    fn get(&self, master_id: u32) -> Option<&Entry> {
        self.0.iter().find(|e| e.com2us_id == master_id)
    }

    pub fn name(&self, master_id: u32) -> Option<&str> {
        self.get(master_id).map(|e| e.name.as_str())
    }

    /// Fichier de l'icône SWARFARM, s'il est connu.
    pub fn image(&self, master_id: u32) -> Option<&str> {
        Some(self.get(master_id)?.image_filename.as_str()).filter(|f| !f.is_empty())
    }

    pub fn lead(&self, master_id: u32) -> Option<&Lead> {
        self.get(master_id)?.lead.as_ref()
    }

    /// Archétype au code de `unit_style` d'un artefact : 1 attaque, 2 défense, 3 PV, 4 soutien.
    /// `None` pour `material`, `none`, un monstre inconnu ou un cache sans archétype.
    pub fn archetype(&self, master_id: u32) -> Option<u8> {
        match self.get(master_id)?.archetype.to_ascii_lowercase().as_str() {
            "attack" => Some(1),
            "defense" => Some(2),
            "hp" => Some(3),
            "support" => Some(4),
            _ => None,
        }
    }

    /// `master_id` des monstres dont le nom correspond, sans tenir compte de la casse.
    pub fn find(&self, name: &str) -> Vec<u32> {
        self.0
            .iter()
            .filter(|e| e.name.eq_ignore_ascii_case(name))
            .map(|e| e.com2us_id)
            .collect()
    }
}

#[derive(Deserialize)]
struct Page<T> {
    count: usize,
    results: Vec<T>,
}

/// Requêtes SWARFARM en parallèle : assez pour ne plus attendre page après page, peu pour ne
/// pas se faire limiter.
const PARALLEL: usize = 8;

/// Une page, avec deux nouvelles tentatives espacées : SWARFARM limite le débit.
fn page<T: DeserializeOwned>(url: &str) -> Result<Page<T>, String> {
    let mut tries = 0;
    loop {
        match ureq::get(url)
            .call()
            .and_then(|r| r.into_body().read_json())
        {
            Ok(p) => return Ok(p),
            Err(_) if tries < 2 => {
                tries += 1;
                std::thread::sleep(Duration::from_secs(tries));
            }
            Err(e) => return Err(format!("SWARFARM request {url} failed: {e}")),
        }
    }
}

/// Toutes les pages d'une liste SWARFARM : la première donne le nombre de pages, les autres
/// partent `PARALLEL` à la fois, dans l'ordre à l'arrivée.
pub(crate) fn fetch_all<T: DeserializeOwned + Send>(url: &str) -> Result<Vec<T>, String> {
    use rayon::prelude::*;
    let first: Page<T> = page(url)?;
    let pages = first.count.div_ceil(first.results.len().max(1));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(PARALLEL)
        .build()
        .map_err(|e| e.to_string())?;
    let what = url.trim_end_matches('/').rsplit('/').next().unwrap_or(url);
    PROGRESS.begin_count(format!("SWARFARM {what}"), pages as u64);
    PROGRESS.step();
    let rest: Result<Vec<Vec<T>>, String> = pool.install(|| {
        (2..=pages)
            .into_par_iter()
            .map(|n| {
                let p = page(&format!("{url}?page={n}")).map(|p| p.results);
                PROGRESS.step();
                p
            })
            .collect()
    });
    PROGRESS.begin("");
    let rest = rest?;
    let mut items = first.results;
    items.extend(rest.into_iter().flatten());
    Ok(items)
}

/// Lit un cache SWARFARM de `data/` ; `what` le nomme dans le message d'erreur.
pub(crate) fn load_json<T: DeserializeOwned>(
    path: impl AsRef<Path>,
    what: &str,
) -> Result<T, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "{what} {} unreadable ({e}): run `swrayon bestiary`",
            path.display()
        )
    })?;
    serde_json::from_str(&text).map_err(|e| format!("{what} {} invalid: {e}", path.display()))
}

pub(crate) fn save_json<T: Serialize>(value: &T, path: impl AsRef<Path>) -> Result<(), String> {
    let path = path.as_ref();
    let json = serde_json::to_string(value).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("Cannot write {}: {e}", path.display()))
}
