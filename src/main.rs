use std::sync::mpsc;
use std::time::{Duration, Instant};

use swrayon::assign::Assignment;
use swrayon::report;
use swrayon::search::{PROGRESS, SearchOutcome};
use swrayon::stats::{self, Sheet};

const USAGE: &str = "Usage: swrayon bestiary | swrayon run <criteria.toml> [--export <file>] [--debug] \
                     | swrayon current <criteria.toml> [--export <file>] [--debug]";
const BESTIARY: &str = "data/bestiary.json";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("bestiary" | "bestiaire") => bestiary_command(),
        Some("dungeons") => swrayon::refresh_bundled_dungeons("assets/dungeons.json").map(|d| {
            println!(
                "{} dungeon floors written to assets/dungeons.json",
                d.0.len()
            );
        }),
        Some("run") => run(&args[1..], false),
        Some("current" | "actuel") => run(&args[1..], true),
        _ => Err(USAGE.to_string()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn bestiary_command() -> Result<(), String> {
    let (bestiary, skills) = swrayon::download_caches("data")?;
    println!(
        "{} monsters and {} skills written to data/",
        bestiary.0.len(),
        skills.0.len()
    );
    Ok(())
}

/// `run` cherche les builds ; `actuel` (`current`) évalue les runes en place, sans recherche.
fn run(args: &[String], current: bool) -> Result<(), String> {
    let start = Instant::now();
    let debug = args.iter().any(|a| a == "--debug");
    let args: Vec<&String> = args.iter().filter(|a| *a != "--debug").collect();
    let (criteria_path, export_path) = match args[..] {
        [c] => (c, swrayon::default_export()?),
        [c, flag, e] if flag == "--export" => (c, e.into()),
        _ => return Err(USAGE.to_string()),
    };
    let compute = || swrayon::compute(criteria_path, &export_path, BESTIARY, current);
    let (report, assignments, out, warnings) = if current {
        compute()?
    } else {
        with_progress(start, compute)?
    };
    for w in &warnings {
        println!("Warning: {w}");
    }
    print!("{}", report::render(&report));
    if debug {
        eprint!("{}", debug_text(&assignments, &report));
    }
    println!(
        "Result written to {} — computed in {:.2} s",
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
                // Plus long que le terminal, la ligne passerait à la ligne et `` ne l'effacerait plus.
                let line: String = line.chars().take(79).collect();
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
            "free".to_string()
        } else {
            sets.join(" or ")
        };
        let _ = writeln!(out, "  sets: {sets}");
        for (slot, mains) in [(2, &c.slot2), (4, &c.slot4), (6, &c.slot6)] {
            if !mains.is_empty() {
                let names: Vec<&str> = mains.iter().map(|s| s.name()).collect();
                let _ = writeln!(out, "  slot {slot}: {}", names.join(", "));
            }
        }
        let bounds = |side: &str, b: &[Option<f64>; 8]| -> Vec<String> {
            Sheet::ALL
                .into_iter()
                .filter_map(|f| b[f].map(|v| format!("{side} {} {v}", f.name())))
                .collect()
        };
        let mut limits = bounds("min", &c.min);
        limits.extend(bounds("max", &c.max));
        let _ = writeln!(
            out,
            "  bounds (SPD as combat speed): {}",
            if limits.is_empty() {
                "none".to_string()
            } else {
                limits.join(", ")
            }
        );
        if !a.trace.speed_bounds.is_empty() {
            let _ = writeln!(out, "  SPD: {}", a.trace.speed_bounds.join(", "));
        }
        let weights: Vec<String> = Sheet::ALL
            .into_iter()
            .filter(|&f| c.weights[f] != 0.0)
            .map(|f| format!("{} {}", f.name(), c.weights[f]))
            .collect();
        let _ = writeln!(out, "  weights: {}", weights.join(", "));
        let _ = writeln!(out, "  speed bonus (account + lead): {} %", c.spd_bonus_pct);
        let s = &a.trace.search;
        if !s.candidates.is_empty() {
            let slots: Vec<String> = s
                .candidates
                .iter()
                .enumerate()
                .map(|(k, (before, after))| format!("slot {}: {before} → {after}", k + 1))
                .collect();
            let _ = writeln!(
                out,
                "  candidates (before → after dominance): {}",
                slots.join(", ")
            );
            let _ = writeln!(
                out,
                "  search: {} nodes, {} pruned, {} top branches, {:.2} s, {threads} threads",
                s.nodes,
                s.pruned,
                s.branches,
                s.elapsed.as_secs_f64()
            );
        }
        if a.trace.tried > 1 {
            let _ = writeln!(
                out,
                "  builds tried (backtracking included): {}",
                a.trace.tried
            );
        }
        if a.trace.rejected > 0 {
            let _ = writeln!(
                out,
                "  rejected by the look-ahead check: {}",
                a.trace.rejected
            );
        }
        if matches!(a.outcome, SearchOutcome::Impossible { .. }) {
            let maxes: Vec<String> = s
                .relaunches
                .iter()
                .map(|(stat, max)| format!("{stat} max {max}"))
                .collect();
            let _ = writeln!(out, "  relaunches: {}", maxes.join(", "));
        }
    }
    for t in &report.teams {
        let _ = writeln!(out, "[debug] team {}", t.name);
        for line in &t.order.trace {
            let _ = writeln!(out, "  {line}");
        }
    }
    out
}
