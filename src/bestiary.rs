//! Bestiaire SWARFARM mis en cache dans `data/bestiary.json` : nom, élément et lead par monstre.

use serde::{Deserialize, Serialize};

pub const URL: &str = "https://swarfarm.com/api/v2/monsters/";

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
}

// ponytail: recherche linéaire sur ~3 000 entrées, une HashMap si ça compte un jour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Bestiary(pub Vec<Entry>);

#[derive(Deserialize)]
struct Page {
    next: Option<String>,
    results: Vec<Entry>,
}

impl Bestiary {
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| {
            format!(
                "Bestiaire {} illisible ({e}) : lancez `swrayon bestiaire`",
                path.display()
            )
        })?;
        serde_json::from_str(&text)
            .map_err(|e| format!("Bestiaire {} invalide : {e}", path.display()))
    }

    /// Parcourt toutes les pages de l'API SWARFARM (le lead y est déjà détaillé).
    pub fn download() -> Result<Self, String> {
        let mut entries = Vec::new();
        let mut url = Some(URL.to_string());
        while let Some(u) = url {
            let page: Page = ureq::get(&u)
                .call()
                .and_then(|r| r.into_body().read_json())
                .map_err(|e| format!("Échec de la requête SWARFARM {u} : {e}"))?;
            entries.extend(page.results);
            url = page.next;
        }
        Ok(Self(entries))
    }

    pub fn save(&self, path: impl AsRef<std::path::Path>) -> Result<(), String> {
        let path = path.as_ref();
        let json = serde_json::to_string(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json)
            .map_err(|e| format!("Impossible d'écrire {} : {e}", path.display()))
    }

    fn get(&self, master_id: u32) -> Option<&Entry> {
        self.0.iter().find(|e| e.com2us_id == master_id)
    }

    pub fn name(&self, master_id: u32) -> Option<&str> {
        self.get(master_id).map(|e| e.name.as_str())
    }

    pub fn lead(&self, master_id: u32) -> Option<&Lead> {
        self.get(master_id)?.lead.as_ref()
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
