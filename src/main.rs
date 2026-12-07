use std::sync::mpsc;
use std::time::{Duration, Instant};

use swrayon::assign::Assignment;
use swrayon::coherence::{self, Verdict};
use swrayon::report;
use swrayon::search::{PROGRESS, SearchOutcome};
use swrayon::stats::{self, Sheet};

const USAGE: &str = "Usage: swrayon bestiary | swrayon run <criteria.toml> [--export <file>] [--debug] \
                     | swrayon current <criteria.toml> [--export <file>] [--debug]                      | swrayon coherence [--export <file>] [--sell <percent>] [--fast <count>]";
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
        Some("coherence") => coherence(&args[1..]),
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

/// Juge chaque rune de l'export : archétype, cohérence, valeur, verdict, gemme et meules.
fn coherence(args: &[String]) -> Result<(), String> {
    let (mut export, mut sell, mut fast) = (None, 90.0, 10);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--export" => export = Some(value.into()),
            "--fast" => {
                fast = value
                    .parse::<usize>()
                    .map_err(|_| format!("--fast expects a rune count, got {value}"))?
            }
            "--sell" => {
                sell = value
                    .parse::<f64>()
                    .map_err(|_| format!("--sell expects a percentage, got {value}"))?
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    let export = match export {
        Some(e) => e,
        None => swrayon::default_export()?,
    };
    let account = swrayon::export::load(&export)?;
    // Sans bestiaire, le porteur s'affiche par son unit_id.
    let bestiary = swrayon::bestiary::Bestiary::load(BESTIARY).ok();
    let owner = |unit_id: u64| {
        account
            .monsters
            .iter()
            .find(|m| m.unit_id == unit_id)
            .and_then(|m| bestiary.as_ref()?.name(m.master_id))
            .map_or_else(|| unit_id.to_string(), str::to_string)
    };
    let runes: std::collections::HashMap<u64, &swrayon::export::Rune> =
        account.runes.iter().map(|r| (r.id, r)).collect();
    let mut verdicts = coherence::evaluate(&account, sell / 100.0, fast);
    verdicts.sort_by(|a, b| a.verdict.cmp(&b.verdict).then(b.value.total_cmp(&a.value)));
    for v in Verdict::ALL {
        let n = verdicts.iter().filter(|r| r.verdict == v).count();
        println!("{:<10} {n}", v.name());
    }
    println!();
    println!(
        "{:>11}  S  {:<13} ★   Lvl {:<18} {:<11} {:>5} {:>5} {:>5} {:>5}  {:<9}  Gem / grinds",
        "Rune", "Set", "Owner", "Archetype", "Coh", "Value", "Pot", "Rank", "Verdict"
    );
    let pct = |x: f64| format!("{:.0}%", x * 100.0);
    for v in &verdicts {
        let r = runes[&v.rune_id];
        let tips: Vec<String> = v
            .gem
            .iter()
            .map(|g| g.text())
            .chain((!v.grinds.is_empty()).then(|| coherence::grinds_text(&v.grinds)))
            .chain(v.fast.then(|| "top SPD".to_string()))
            .collect();
        println!(
            "{:>11}  {}  {:<13} {}{:<2} +{:<2} {:<18} {:<11} {:>5} {:>5} {:>5} {:>5}  {:<9}  {}",
            r.id,
            r.slot,
            stats::set_name(r.set_id).unwrap_or("?"),
            r.stars,
            if r.ancient { "A" } else { "" },
            r.upgrade,
            r.owner.map(owner).unwrap_or_default(),
            v.archetype.map_or("—", |a| a.name()),
            pct(v.coherence),
            pct(v.value),
            pct(v.potential),
            pct(v.rank),
            v.verdict.name(),
            tips.join(" · ")
        );
    }
    Ok(())
}

/// `run` cherche les builds ; `current` évalue les runes en place, sans recherche.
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
    let done = if current {
        compute()?
    } else {
        with_progress(start, compute)?
    };
    for w in &done.warnings {
        println!("Warning: {w}");
    }
    print!("{}", report::render(&done.report));
    if debug {
        eprint!("{}", debug_text(&done.assignments, &done.report));
    }
    println!(
        "Result written to {} — computed in {:.2} s",
        done.path.display(),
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
