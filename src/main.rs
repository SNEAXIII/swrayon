use swrayon::assign::{self, Assignment};
use swrayon::bestiary::Bestiary;
use swrayon::config::{self, Mode};
use swrayon::export;
use swrayon::search::SearchOutcome;

const USAGE: &str = "Usage : swrayon bestiaire | swrayon run <criteres.toml> [--export <fichier>]";
const BESTIARY: &str = "data/bestiary.json";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("bestiaire") => bestiaire(),
        Some("run") => run(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn bestiaire() -> Result<(), String> {
    let bestiary = Bestiary::download()?;
    std::fs::create_dir_all("data").map_err(|e| format!("Impossible de créer data/ : {e}"))?;
    bestiary.save(BESTIARY)?;
    println!("{} monstres écrits dans {BESTIARY}", bestiary.0.len());
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    let (criteria_path, export_path) = match args {
        [c] => (c, default_export()?),
        [c, flag, e] if flag == "--export" => (c, e.into()),
        _ => return Err(USAGE.to_string()),
    };
    let account = export::load(&export_path)?;
    let bestiary = Bestiary::load(BESTIARY)?;
    let config = config::load(criteria_path, &account, &bestiary)?;
    if config.mode == Mode::Equilibre {
        return Err(
            "Le mode équilibré n'est pas encore disponible : utilisez mode = \"glouton\"".into(),
        );
    }
    print_assignments(&assign::greedy(&account, &config));
    Ok(())
}

/// Le seul `.json` de `data/` hors `bestiary.json`.
fn default_export() -> Result<std::path::PathBuf, String> {
    let dir = std::fs::read_dir("data")
        .map_err(|e| format!("Impossible de lire data/ ({e}) : précisez --export <fichier>"))?;
    let found: Vec<_> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter(|p| p.file_name().is_some_and(|n| n != "bestiary.json"))
        .collect();
    match &found[..] {
        [p] => Ok(p.clone()),
        [] => Err("Aucun export .json dans data/ : précisez --export <fichier>".into()),
        _ => Err("Plusieurs exports .json dans data/ : précisez --export <fichier>".into()),
    }
}

// ponytail: affichage minimal, remplacé par le rapport complet (tâche 6).
fn print_assignments(assignments: &[Assignment]) {
    for a in assignments {
        match &a.outcome {
            SearchOutcome::Found { score, .. } => println!("{} : score {score:.1}", a.name),
            SearchOutcome::Impossible { blocking } => {
                let why: Vec<String> = blocking
                    .iter()
                    .map(|(stat, asked, max)| format!("{stat} ≥ {asked:.0} demandé, {max:.0} max"))
                    .collect();
                println!("{} : impossible ({})", a.name, why.join(", "));
            }
            SearchOutcome::NoBuild { reason } => println!("{} : aucun build ({reason})", a.name),
        }
    }
}
