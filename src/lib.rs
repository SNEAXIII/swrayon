pub mod assign;
pub mod bestiary;
pub mod config;
pub mod derived;
pub mod dungeons;
pub mod export;
pub mod report;
pub mod search;
pub mod skills;
pub mod stats;
pub mod turns;

use std::path::{Path, PathBuf};

use assign::Assignment;
use bestiary::Bestiary;
use dungeons::Dungeons;
use report::Report;
use skills::Skills;

/// Les caches SWARFARM, dans le dossier du bestiaire.
const CACHES: [&str; 3] = ["bestiary.json", "skills.json", "donjons.json"];

/// Charge l'export, le bestiaire et les critères, calcule, puis écrit le rapport à côté du TOML :
/// `resultat.json`, ou `resultat-actuel.json` si `current` (les runes en place, sans recherche,
/// la commande `actuel`). Les skills et les donjons, à côté du bestiaire, ne se chargent que si
/// les critères en ont besoin. Renvoie le rapport, les affectations (pour `--debug`), le chemin
/// écrit et les avertissements des critères.
pub fn compute(
    criteria_path: impl AsRef<Path>,
    export_path: impl AsRef<Path>,
    bestiary_path: impl AsRef<Path>,
    current: bool,
) -> Result<(Report, Vec<Assignment>, PathBuf, Vec<String>), String> {
    let criteria_path = criteria_path.as_ref();
    let bestiary_path = bestiary_path.as_ref();
    let account = export::load(export_path)?;
    let bestiary = Bestiary::load(bestiary_path)?;
    let raw = config::read(criteria_path)?;
    let skills = raw
        .needs_skills()
        .then(|| Skills::load(bestiary_path.with_file_name(CACHES[1])))
        .transpose()?;
    let dungeons = raw
        .needs_dungeons()
        .then(|| Dungeons::load(bestiary_path.with_file_name(CACHES[2])))
        .transpose()?;
    let config = config::resolve(
        &raw,
        &account,
        &bestiary,
        skills.as_ref(),
        dungeons.as_ref(),
    )
    .map_err(|e| format!("{} : {e}", criteria_path.display()))?;
    let (report, assignments) = if current {
        let assignments = assign::current(&account, &config);
        let report = report::build(&account, &bestiary, &config.teams, &assignments);
        (report, assignments)
    } else {
        let assignments = assign::run(&account, &config);
        let before = assign::current(&account, &config);
        let report =
            report::build_compared(&account, &bestiary, &config.teams, &before, &assignments);
        (report, assignments)
    };
    let out = criteria_path.with_file_name(if current {
        "resultat-actuel.json"
    } else {
        "resultat.json"
    });
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(&out, json)
        .map_err(|e| format!("Impossible d'écrire {} : {e}", out.display()))?;
    Ok((report, assignments, out, config.warnings))
}

/// Télécharge depuis SWARFARM le bestiaire, les skills et les donjons, puis les écrit dans `dir`
/// sous les noms de [`CACHES`].
pub fn download_caches(dir: impl AsRef<Path>) -> Result<(Bestiary, Skills, Dungeons), String> {
    let dir = dir.as_ref();
    let (bestiary, names) = Bestiary::download()?;
    let skills = Skills::download()?;
    let dungeons = Dungeons::download(&names)?;
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Impossible de créer {} : {e}", dir.display()))?;
    bestiary.save(dir.join(CACHES[0]))?;
    skills.save(dir.join(CACHES[1]))?;
    dungeons.save(dir.join(CACHES[2]))?;
    Ok((bestiary, skills, dungeons))
}

/// Le seul `.json` de `data/` hors les caches SWARFARM et les `resultat*.json`.
pub fn default_export() -> Result<PathBuf, String> {
    let dir = std::fs::read_dir("data")
        .map_err(|e| format!("Impossible de lire data/ ({e}) : précisez --export <fichier>"))?;
    let found: Vec<_> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !CACHES.contains(&n) && !n.starts_with("resultat"))
        })
        .collect();
    match &found[..] {
        [p] => Ok(p.clone()),
        [] => Err("Aucun export .json dans data/ : précisez --export <fichier>".into()),
        _ => Err("Plusieurs exports .json dans data/ : précisez --export <fichier>".into()),
    }
}
