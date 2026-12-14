pub mod assign;
pub mod bestiary;
pub mod coherence;
pub mod combat;
pub mod config;
pub mod damage;
pub mod derived;
pub mod dungeons;
pub mod export;
pub mod gear;
pub mod live;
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
const CACHES: [&str; 3] = ["bestiary.json", "skills.json", "dungeons.json"];

/// Ce que [`compute`] renvoie.
pub struct Computed {
    pub report: Report,
    /// Les affectations brutes, pour `--debug`.
    pub assignments: Vec<Assignment>,
    /// Le `result.json` écrit.
    pub path: PathBuf,
    /// Avertissements des critères, à afficher avant le rapport.
    pub warnings: Vec<String>,
}

/// Le calcul en cours : la limite de temps court de sa création à sa fin, sur tous les chemins
/// (erreur comprise), puis le drapeau d'arrêt retombe.
struct Run;

impl Run {
    fn begin(limit: Option<f64>) -> Run {
        search::STOP.begin_run(limit);
        Run
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        search::STOP.end_run();
    }
}

/// Charge l'export, le bestiaire et les critères, calcule, puis écrit le rapport à côté du TOML :
/// `result.json`, ou `result-current.json` si `current` (les runes en place, sans recherche,
/// la commande `current`). Les skills et les donjons, à côté du bestiaire, ne se chargent que si
/// les critères en ont besoin.
///
/// Limite de temps en minutes : `time_limit` l'emporte sur celle du fichier (`time_limit`). Passé
/// la limite, ou après `search::STOP.request_stop()`, le calcul rend le meilleur trouvé et le
/// rapport porte `Report::stopped`.
pub fn compute(
    criteria_path: impl AsRef<Path>,
    export_path: impl AsRef<Path>,
    bestiary_path: impl AsRef<Path>,
    current: bool,
    time_limit: Option<f64>,
) -> Result<Computed, String> {
    let criteria_path = criteria_path.as_ref();
    let bestiary_path = bestiary_path.as_ref();
    let account = export::load(export_path)?;
    let account_warnings = account.warnings.clone();
    let bestiary = Bestiary::load(bestiary_path)?;
    let raw = config::read(criteria_path)?;
    let limit = time_limit.or(raw.time_limit);
    if limit.is_some_and(|m| !(m.is_finite() && m > 0.0)) {
        return Err(format!(
            "{} : the time limit must be a positive number of minutes",
            criteria_path.display()
        ));
    }
    let run = Run::begin(limit.filter(|_| !current));
    let skills = raw
        .needs_skills()
        .then(|| Skills::load(bestiary_path.with_file_name(CACHES[1])))
        .transpose()?;
    let dungeons = raw.needs_dungeons().then(Dungeons::bundled);
    let config = config::resolve(
        &raw,
        &account,
        &bestiary,
        skills.as_ref(),
        dungeons.as_ref(),
    )
    .map_err(|e| format!("{} : {e}", criteria_path.display()))?;
    let mut warnings: Vec<String> = account_warnings
        .into_iter()
        .chain(config.warnings.clone())
        .collect();
    // Contrainte de kill : les équipes dont le donjon a des tours sont simulées par le solveur.
    let kill = match (&skills, &dungeons) {
        (Some(skills), Some(dungeons)) if !current => Some(
            assign::KillCheck::new(&raw, &config, &bestiary, skills, dungeons)
                .map_err(|e| format!("{} : {e}", criteria_path.display()))?,
        ),
        _ => {
            if !current && raw.teams.iter().any(config::TeamEntry::has_turns) {
                warnings.push("skills not loaded: the teams' waves are not simulated".into());
            }
            None
        }
    };
    let (report, assignments) = if current {
        let assignments = assign::equipped_builds(&account, &config);
        let report = report::build(&account, &bestiary, &config.teams, &assignments);
        (report, assignments)
    } else {
        let assignments = assign::optimize(&account, &config, kill.as_ref());
        let before = assign::equipped_builds(&account, &config);
        let report =
            report::build_compared(&account, &bestiary, &config.teams, &before, &assignments);
        (report, assignments)
    };
    let mut report = report;
    report.stopped = search::STOP.end_run();
    drop(run);
    // ponytail: sans cache des skills chargé (aucun skill de dégâts ni tour dans le TOML), le
    // rapport ne dit pas quels skills sont sous leur niveau max.
    if let Some(skills) = &skills {
        report::note_skills_not_max(&mut report, &account, skills);
    }
    let path = criteria_path.with_file_name(if current {
        "result-current.json"
    } else {
        "result.json"
    });
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    Ok(Computed {
        report,
        assignments,
        path,
        warnings,
    })
}

/// Télécharge depuis SWARFARM le bestiaire et les skills, puis les écrit dans `dir` sous les noms
/// de [`CACHES`]. Les donjons sont figés dans le code : voir [`Dungeons::bundled`].
pub fn download_caches(dir: impl AsRef<Path>) -> Result<(Bestiary, Skills), String> {
    let dir = dir.as_ref();
    let (bestiary, _, _) = Bestiary::download()?;
    let skills = Skills::download()?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    bestiary.save(dir.join(CACHES[0]))?;
    skills.save(dir.join(CACHES[1]))?;
    Ok((bestiary, skills))
}

/// Le plus haut étage de chaque donjon de fin de jeu, gardé dans `assets/dungeons.json` : les
/// autres (Halls, étages bas) ne se runent pas avec un optimiseur.
const USEFUL_FLOORS: [&str; 10] = [
    "Giant's Keep B12",
    "Dragon's Lair B12",
    "Necropolis B12",
    "Steel Fortress B10",
    "Punisher's Crypt B10",
    "Spiritual Realm B10",
    "Giant's Keep (Abyss) B2",
    "Dragon's Lair (Abyss) B2",
    "Necropolis (Abyss) B2",
    "Spiritual Realm (Abyss) B2",
];

/// Régénère `assets/dungeons.json` depuis SWARFARM (les étages de [`USEFUL_FLOORS`]), en gardant
/// les étages écrits à la main qu'il n'a pas. Pour le dépôt : le fichier est versionné.
pub fn refresh_bundled_dungeons(path: impl AsRef<Path>) -> Result<Dungeons, String> {
    let (_, names, monster_skills) = Bestiary::download()?;
    let skills = Skills::download()?;
    let mut fresh = Dungeons::download(&names, &monster_skills, &skills)?;
    fresh.0.retain(|f| USEFUL_FLOORS.contains(&f.name.as_str()));
    let manual: Vec<_> = Dungeons::bundled()
        .0
        .into_iter()
        .filter(|f| fresh.floor(&f.name).is_none())
        .collect();
    fresh.0.extend(manual);
    fresh.save(path)?;
    Ok(fresh)
}

/// Le seul `.json` de `data/` hors les caches SWARFARM et les `result*.json`.
pub fn default_export() -> Result<PathBuf, String> {
    let dir = std::fs::read_dir("data")
        .map_err(|e| format!("Cannot read data/ ({e}): pass --export <file>"))?;
    let found: Vec<_> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !CACHES.contains(&n) && !n.starts_with("result"))
        })
        .collect();
    match &found[..] {
        [p] => Ok(p.clone()),
        [] => Err("No .json export in data/: pass --export <file>".into()),
        _ => Err("Several .json exports in data/: pass --export <file>".into()),
    }
}
