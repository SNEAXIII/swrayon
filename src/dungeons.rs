//! Étages des donjons de Cairos, d'après SWARFARM, mis en cache dans `data/donjons.json`
//! (règles : `docs/donjons.md`).

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::bestiary::{fetch_all, load_json, save_json};

pub const DUNGEONS_URL: &str = "https://swarfarm.com/api/v2/dungeons/";
pub const LEVELS_URL: &str = "https://swarfarm.com/api/v2/levels/";

/// Un ennemi d'une vague : nom, PV, DEF, SPD et RES (en %).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Enemy {
    pub name: String,
    pub hp: u32,
    pub def: u32,
    pub spd: u32,
    pub res: u32,
    /// « Fire », « Water »… ; vide dans un cache d'avant les éléments.
    #[serde(default)]
    pub element: String,
    /// ATK de l'ennemi ; 0 dans un cache d'avant le simulateur de combat.
    #[serde(default)]
    pub atk: u32,
    /// Bonus de taux de critique de l'ennemi, en %.
    #[serde(default)]
    pub crit_bonus: i32,
    /// Ids com2us de ses skills, dans l'ordre de SWARFARM.
    #[serde(default)]
    pub skills: Vec<u32>,
}

/// Un étage, nommé `<nom SWARFARM> B<étage>`, par exemple `Giant's Keep B12`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Floor {
    pub name: String,
    pub waves: Vec<Vec<Enemy>>,
}

/// Ce que swrayon tire d'un étage : vitesses à simuler, cible des dégâts, caps d'accu et de crit.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// SPD du trash le plus rapide (toutes les vagues sauf la dernière), s'il y en a.
    pub fastest_trash: Option<u32>,
    /// Le plus rapide des trash dont les PV atteignent 2,5 × la médiane des PV du trash.
    pub mini_boss: Option<Enemy>,
    /// L'ennemi de la dernière vague qui a le plus de PV, hors `Tower…`.
    pub boss: Enemy,
    /// RES la plus haute de tous les ennemis, toutes vagues : le cap d'accu.
    pub max_res: u32,
    /// Éléments de tous les ennemis, toutes vagues (vides si le cache ne les a pas).
    pub elements: Vec<String>,
}

impl Floor {
    /// `None` si la dernière vague n'a pas d'ennemi hors `Tower…`.
    pub fn summary(&self) -> Option<Summary> {
        let (last, trash_waves) = self.waves.split_last()?;
        let boss = last
            .iter()
            .filter(|e| !e.name.starts_with("Tower"))
            .max_by_key(|e| e.hp)?
            .clone();
        let trash: Vec<&Enemy> = trash_waves.iter().flatten().collect();
        let mut hps: Vec<u32> = trash.iter().map(|e| e.hp).collect();
        hps.sort_unstable();
        let mini_boss = hps.get(hps.len() / 2).and_then(|&median| {
            let threshold = 2.5 * f64::from(median);
            trash
                .iter()
                .filter(|e| f64::from(e.hp) >= threshold)
                .max_by_key(|e| e.spd)
                .map(|e| (*e).clone())
        });
        let all = self.waves.iter().flatten();
        Some(Summary {
            fastest_trash: trash.iter().map(|e| e.spd).max(),
            mini_boss,
            boss,
            max_res: all.clone().map(|e| e.res).max().unwrap_or(0),
            elements: all.map(|e| e.element.clone()).collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Dungeons(pub Vec<Floor>);

#[derive(Deserialize)]
struct ApiDungeon {
    id: u32,
    name: String,
    category: Option<String>,
}

#[derive(Deserialize)]
struct ApiLevel {
    dungeon: u32,
    floor: u32,
    waves: Vec<ApiWave>,
}

#[derive(Deserialize)]
struct ApiWave {
    enemies: Vec<ApiEnemy>,
}

#[derive(Deserialize)]
struct ApiEnemy {
    monster: u32,
    hp: Option<u32>,
    defense: Option<u32>,
    speed: Option<u32>,
    resist: Option<u32>,
    attack: Option<u32>,
    crit_bonus: Option<i32>,
}

impl Dungeons {
    /// Les étages figés dans `assets/dungeons.json`, versionnés avec le code : les donjons de
    /// Cairos tirés de SWARFARM (`swrayon dungeons` les régénère) et les étages écrits à la main
    /// que SWARFARM n'a pas (Rift Raid R5 : RES du boss 30).
    pub fn bundled() -> Self {
        serde_json::from_str(include_str!("../assets/dungeons.json"))
            .expect("assets/dungeons.json est valide")
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        load_json(path, "Dungeon cache")
    }

    /// Les étages des donjons de Cairos ayant des vagues. `names` donne le nom et l'élément des
    /// monstres par clé SWARFARM, `monster_skills` leurs skills (clés SWARFARM, voir
    /// [`crate::bestiary::Bestiary::download`]) que `skills` traduit en ids com2us.
    pub fn download(
        names: &crate::bestiary::Names,
        monster_skills: &crate::bestiary::MonsterSkills,
        skills: &crate::skills::Skills,
    ) -> Result<Self, String> {
        let com2us: HashMap<u32, u32> = skills.0.iter().map(|s| (s.id, s.com2us_id)).collect();
        let dungeons: HashMap<u32, String> = fetch_all::<ApiDungeon>(DUNGEONS_URL)?
            .into_iter()
            // SWARFARM a 4 donjons « UNKNOWN DUNGEON » aux étages homonymes.
            .filter(|d| {
                d.category.as_deref() == Some("Cairos Dungeon") && d.name != "UNKNOWN DUNGEON"
            })
            .map(|d| (d.id, d.name))
            .collect();
        let mut levels: Vec<ApiLevel> = fetch_all(LEVELS_URL)?;
        levels.retain(|l| dungeons.contains_key(&l.dungeon) && !l.waves.is_empty());
        levels.sort_by_key(|l| (l.dungeon, l.floor));
        let floors = levels
            .into_iter()
            .map(|l| Floor {
                name: format!("{} B{}", dungeons[&l.dungeon], l.floor),
                waves: l
                    .waves
                    .into_iter()
                    .map(|w| {
                        w.enemies
                            .into_iter()
                            .map(|e| Enemy {
                                name: names
                                    .get(&e.monster)
                                    .map_or_else(|| format!("#{}", e.monster), |n| n.0.clone()),
                                element: names
                                    .get(&e.monster)
                                    .map_or_else(String::new, |n| n.1.clone()),
                                hp: e.hp.unwrap_or(0),
                                def: e.defense.unwrap_or(0),
                                spd: e.speed.unwrap_or(0),
                                res: e.resist.unwrap_or(0),
                                atk: e.attack.unwrap_or(0),
                                crit_bonus: e.crit_bonus.unwrap_or(0),
                                skills: monster_skills
                                    .get(&e.monster)
                                    .into_iter()
                                    .flatten()
                                    .filter_map(|k| com2us.get(k).copied())
                                    .collect(),
                            })
                            .collect()
                    })
                    .collect(),
            })
            .collect();
        Ok(Self(floors))
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), String> {
        save_json(self, path)
    }

    /// L'étage de ce nom, au format exact `<nom SWARFARM> B<étage>`.
    pub fn floor(&self, name: &str) -> Option<&Floor> {
        self.0.iter().find(|f| f.name == name)
    }
}
