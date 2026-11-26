use std::sync::mpsc;
use std::time::{Duration, Instant};

use swrayon::assign::{self, Assignment};
use swrayon::bestiary::Bestiary;
use swrayon::config;
use swrayon::search::{PROGRESS, SearchOutcome};
use swrayon::stats::{self, Fiche};
use swrayon::{export, report};

const USAGE: &str = "Usage : swrayon bestiaire | swrayon run <criteres.toml> [--export <fichier>] \
                     [--debug] | swrayon actuel <criteres.toml> [--export <fichier>] [--debug]";
const BESTIARY: &str = "data/bestiary.json";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("bestiaire") => bestiaire(),
        Some("run") => run(&args[1..], false),
        Some("actuel") => run(&args[1..], true),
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

/// `run` cherche les builds ; `actuel` (`current`) évalue les runes en place, sans recherche.
fn run(args: &[String], current: bool) -> Result<(), String> {
    let start = Instant::now();
    let debug = args.iter().any(|a| a == "--debug");
    let args: Vec<&String> = args.iter().filter(|a| *a != "--debug").collect();
    let (criteria_path, export_path) = match args[..] {
        [c] => (c, default_export()?),
        [c, flag, e] if flag == "--export" => (c, e.into()),
        _ => return Err(USAGE.to_string()),
    };
    let account = export::load(&export_path)?;
    let bestiary = Bestiary::load(BESTIARY)?;
    let config = config::load(criteria_path, &account, &bestiary)?;
    let assignments = if current {
        assign::current(&account, &config)
    } else {
        with_progress(start, || assign::run(&account, &config))
    };
    let report = if current {
        report::build(&account, &bestiary, &config.teams, &assignments)
    } else {
        let before = assign::current(&account, &config);
        report::build_compared(&account, &bestiary, &config.teams, &before, &assignments)
    };
    print!("{}", report::render(&report));
    if debug {
        eprint!("{}", debug_text(&assignments, &report));
    }

    let out = std::path::Path::new(criteria_path).with_file_name(if current {
        "resultat-actuel.json"
    } else {
        "resultat.json"
    });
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

/// Lance `work` en affichant la progression sur stderr, au plus une fois par seconde, sur une
/// seule ligne (`\r`) effacée à la fin.
fn with_progress<T>(start: Instant, work: impl FnOnce() -> T) -> T {
    let (done, wait) = mpsc::channel::<()>();
    let ticker = std::thread::spawn(move || {
        let mut width = 0;
        while let Err(mpsc::RecvTimeoutError::Timeout) = wait.recv_timeout(Duration::from_secs(1)) {
            if let Some(line) = PROGRESS.line(start.elapsed()) {
                eprint!("\r{line:<width$}");
                width = width.max(line.chars().count());
            }
        }
        if width > 0 {
            eprint!("\r{:width$}\r", "");
        }
    });
    let out = work();
    drop(done);
    // Le fil ne fait qu'écrire sur stderr : s'il a paniqué, il n'y a rien à rattraper.
    let _ = ticker.join();
    out
}

/// `--debug` : par monstre, les critères appliqués et les compteurs de la recherche ; par équipe,
/// la simulation tick par tick.
fn debug_text(assignments: &[Assignment], report: &report::Report) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let threads = rayon::current_num_threads();
    let n = assignments.len();
    for (place, a) in assignments.iter().enumerate() {
        let c = &a.criteria;
        let _ = writeln!(out, "[debug] {} ({}/{n})", a.name, place + 1);
        let sets: Vec<String> = c
            .sets
            .iter()
            .map(|combo| {
                let names: Vec<&str> = combo
                    .iter()
                    .map(|&s| stats::set_name(s).unwrap_or("?"))
                    .collect();
                names.join(" + ")
            })
            .collect();
        let sets = if sets.is_empty() {
            "libres".to_string()
        } else {
            sets.join(" ou ")
        };
        let _ = writeln!(out, "  sets : {sets}");
        for (slot, mains) in [(2, &c.slot2), (4, &c.slot4), (6, &c.slot6)] {
            if !mains.is_empty() {
                let names: Vec<&str> = mains.iter().map(|s| s.name()).collect();
                let _ = writeln!(out, "  slot {slot} : {}", names.join(", "));
            }
        }
        let bounds = |side: &str, b: &[Option<f64>; 8]| -> Vec<String> {
            Fiche::ALL
                .into_iter()
                .filter_map(|f| b[f].map(|v| format!("{side} {} {v}", f.name())))
                .collect()
        };
        let mut limits = bounds("min", &c.min);
        limits.extend(bounds("max", &c.max));
        let _ = writeln!(
            out,
            "  bornes (SPD en vitesse de combat) : {}",
            if limits.is_empty() {
                "aucune".to_string()
            } else {
                limits.join(", ")
            }
        );
        if !a.trace.speed_bounds.is_empty() {
            let _ = writeln!(out, "  SPD : {}", a.trace.speed_bounds.join(", "));
        }
        let weights: Vec<String> = Fiche::ALL
            .into_iter()
            .filter(|&f| c.weights[f] != 0.0)
            .map(|f| format!("{} {}", f.name(), c.weights[f]))
            .collect();
        let _ = writeln!(out, "  poids : {}", weights.join(", "));
        let _ = writeln!(
            out,
            "  bonus de vitesse (compte + lead) : {} %",
            c.spd_bonus_pct
        );
        let s = &a.trace.search;
        if !s.candidates.is_empty() {
            let slots: Vec<String> = s
                .candidates
                .iter()
                .enumerate()
                .map(|(k, (before, after))| format!("slot {} : {before} → {after}", k + 1))
                .collect();
            let _ = writeln!(
                out,
                "  candidats (avant → après dominance) : {}",
                slots.join(", ")
            );
            let _ = writeln!(
                out,
                "  recherche : {} nœuds, {} élagués, {} branches de tête, {:.2} s, {threads} threads",
                s.nodes,
                s.pruned,
                s.branches,
                s.elapsed.as_secs_f64()
            );
        }
        if a.trace.tried > 1 {
            let _ = writeln!(
                out,
                "  builds essayés (retours en arrière compris) : {}",
                a.trace.tried
            );
        }
        if a.trace.rejected > 0 {
            let _ = writeln!(
                out,
                "  rejetés par la vérification en avance : {}",
                a.trace.rejected
            );
        }
        if matches!(a.outcome, SearchOutcome::Impossible { .. }) {
            let maxes: Vec<String> = s
                .relaunches
                .iter()
                .map(|(stat, max)| format!("{stat} max {max}"))
                .collect();
            let _ = writeln!(out, "  relances : {}", maxes.join(", "));
        }
    }
    for t in &report.teams {
        let _ = writeln!(out, "[debug] équipe {}", t.name);
        for line in &t.order.trace {
            let _ = writeln!(out, "  {line}");
        }
    }
    out
}

/// Le seul `.json` de `data/` hors `bestiary.json` et les `resultat*.json`.
fn default_export() -> Result<std::path::PathBuf, String> {
    let dir = std::fs::read_dir("data")
        .map_err(|e| format!("Impossible de lire data/ ({e}) : précisez --export <fichier>"))?;
    let found: Vec<_> = dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n != "bestiary.json" && !n.starts_with("resultat"))
        })
        .collect();
    match &found[..] {
        [p] => Ok(p.clone()),
        [] => Err("Aucun export .json dans data/ : précisez --export <fichier>".into()),
        _ => Err("Plusieurs exports .json dans data/ : précisez --export <fichier>".into()),
    }
}
