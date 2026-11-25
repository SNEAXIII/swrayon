use swrayon::assign;
use swrayon::bestiary::Bestiary;
use swrayon::config::{self, Mode};
use swrayon::{export, report};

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
    let start = std::time::Instant::now();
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
    let report = report::build(&account, &bestiary, &assign::greedy(&account, &config));
    print!("{}", report::render(&report));

    let out = std::path::Path::new(criteria_path).with_file_name("resultat.json");
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(&out, json)
        .map_err(|e| format!("Impossible d'écrire {} : {e}", out.display()))?;
    println!(
        "Résultat écrit dans {} — calculé en {:.2} s",
        out.display(),
        start.elapsed().as_secs_f64()
    );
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
