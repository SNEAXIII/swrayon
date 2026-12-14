use std::sync::mpsc;
use std::time::{Duration, Instant};

use swrayon::assign::Assignment;
use swrayon::coherence::{self, Verdict};
use swrayon::report;
use swrayon::search::{PROGRESS, SearchOutcome};
use swrayon::stats::{self, Sheet};

const USAGE: &str = "Usage: swrayon bestiary | swrayon run <criteria.toml> [--export <file>] [--debug] [--time-limit <minutes>] \
                     | swrayon current <criteria.toml> [--export <file>] [--debug]                      | swrayon coherence [--export <file>] [--sell <percent>] [--fast <count>] \
                     | swrayon combat <criteria.toml> [--team <name>] [--build] [--export <file>] \
                     | swrayon builds <criteria.toml> <monster> [--top <n>] [--max <n>] [--export <file>] \
                     | swrayon live [--listen <addr:port>] [--out <dir>] \
                     (--build reruns the optimizer and rewrites result.json; without it, the runes \
                     in place are used)";
const BESTIARY: &str = "data/bestiary.json";
const SKILLS: &str = "data/skills.json";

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
        Some("combat") => combat(&args[1..]),
        Some("builds") => builds(&args[1..]),
        Some("live") => live(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn bestiary_command() -> Result<(), String> {
    let (bestiary, skills) = with_progress(Instant::now(), || swrayon::download_caches("data"))?;
    println!(
        "{} monsters and {} skills written to data/",
        bestiary.0.len(),
        skills.0.len()
    );
    Ok(())
}

/// `combat` déroule le donjon d'une équipe du TOML. Sans `--build`, avec les runes en place de
/// l'export ; avec, après l'optimisation (la même que `run`, `result.json` est réécrit).
// ponytail: --build relance la recherche, `result.json` n'étant pas relisible (Report ne se
// désérialise pas) ; un cache du rapport viendra si c'est trop lent.
fn combat(args: &[String]) -> Result<(), String> {
    let (mut criteria, mut export, mut team, mut build) = (None, None, None, false);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build" => build = true,
            "--team" => team = Some(it.next().ok_or(USAGE)?),
            "--export" => export = Some(it.next().ok_or(USAGE)?.into()),
            _ if criteria.is_none() && !arg.starts_with("--") => criteria = Some(arg),
            _ => return Err(USAGE.to_string()),
        }
    }
    let criteria = criteria.ok_or(USAGE)?;
    let export = match export {
        Some(e) => e,
        None => swrayon::default_export()?,
    };
    let account = swrayon::export::load(&export)?;
    let bestiary = swrayon::bestiary::Bestiary::load(BESTIARY)?;
    let skills = swrayon::skills::Skills::load(SKILLS)?;
    let dungeons = swrayon::dungeons::Dungeons::bundled();
    let raw = swrayon::config::read(criteria)?;
    let config =
        swrayon::config::resolve(&raw, &account, &bestiary, Some(&skills), Some(&dungeons))
            .map_err(|e| format!("{criteria} : {e}"))?;
    for w in &config.warnings {
        println!("Warning: {w}");
    }
    let entry = match (&team, &raw.teams[..]) {
        (Some(name), teams) => teams
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| format!("No team named {name} in {criteria}"))?,
        (None, [only]) => only,
        (None, []) => return Err(format!("No [[team]] in {criteria}")),
        (None, teams) => {
            let names: Vec<&str> = teams.iter().map(|t| t.name.as_str()).collect();
            return Err(format!("Pick a team with --team: {}", names.join(", ")));
        }
    };
    let dungeon = entry
        .dungeon
        .as_deref()
        .ok_or_else(|| format!("Team {} has no dungeon", entry.name))?;
    let floor = dungeons
        .floor(dungeon)
        .ok_or_else(|| format!("Unknown dungeon: {dungeon}"))?;
    let done = build
        .then(|| {
            println!("--build: running the optimizer (result.json will be rewritten)...");
            let start = Instant::now();
            with_progress(start, || {
                swrayon::compute(criteria, &export, BESTIARY, false, None)
            })
        })
        .transpose()?;
    let allies = swrayon::combat::fighters(
        &config,
        entry,
        &account,
        &bestiary,
        &skills,
        done.as_ref().map(|d| &d.report),
    )?;
    for a in &allies {
        println!(
            "{}: HP {} ATK {} DEF {} SPD {} CR {} CD {}",
            a.name, a.max_hp, a.atk, a.def, a.speed, a.crit_rate, a.crit_dmg
        );
    }
    let plan = swrayon::combat::plan(entry, Some(floor), &entry.members)?;
    let run = swrayon::combat::simulate(&plan, &allies, floor, &skills);
    print!("{}", swrayon::combat::render(&run, &allies, floor));
    match run.failure() {
        Some(f) => println!("Failure: {f}"),
        None if run
            .waves
            .iter()
            .all(|w| w.status == swrayon::combat::WaveStatus::Cleared) =>
        {
            println!("Every wave cleared")
        }
        None => println!("Some waves are not computed (no sequence)"),
    }
    Ok(())
}

/// Reçoit le flux du plugin SWEX : `events.jsonl` et `profile.json` dans `--out`.
fn live(args: &[String]) -> Result<(), String> {
    let (mut listen, mut out) = ("127.0.0.1:7777".to_string(), "data/live".to_string());
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--listen" => listen = value.clone(),
            "--out" => out = value.clone(),
            _ => return Err(USAGE.to_string()),
        }
    }
    let out = std::path::Path::new(&out);
    println!("Listening on {listen}, writing to {}/", out.display());
    swrayon::live::serve(&listen, out, |r| {
        if r.profile {
            println!("{} -> profile.json", r.command);
        } else {
            println!("{}", r.command);
        }
    })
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
    // ponytail: Ctrl+C reste un arrêt brutal (pas de dépendance pour le signal) ; la limite de
    // temps `--time-limit` fait l'arrêt propre.
    let mut time_limit = None;
    let mut rest: Vec<&String> = Vec::new();
    let mut it = args.iter().filter(|a| *a != "--debug");
    while let Some(arg) = it.next() {
        if arg == "--time-limit" {
            let value = it.next().ok_or(USAGE)?;
            let minutes: f64 = value
                .parse()
                .map_err(|_| format!("--time-limit expects minutes, got {value}"))?;
            time_limit = Some(minutes);
        } else {
            rest.push(arg);
        }
    }
    let args = rest;
    let (criteria_path, export_path) = match args[..] {
        [c] => (c, swrayon::default_export()?),
        [c, flag, e] if flag == "--export" => (c, e.into()),
        _ => return Err(USAGE.to_string()),
    };
    let compute = || swrayon::compute(criteria_path, &export_path, BESTIARY, current, time_limit);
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
/// `builds` : les builds possibles d'un monstre, seul, par score décroissant, sur ses critères du
/// TOML (sets, main stats, min/max, caps de son équipe), sans speed tunes, cut ni contrainte de
/// kill, sur tout le pool. Les `--top` premiers en détail, puis combien il y en a (au plus
/// `--max`) et leur répartition par vitesse de combat.
fn builds(args: &[String]) -> Result<(), String> {
    let (mut criteria, mut name, mut export) = (None, None, None);
    let (mut top, mut max) = (20usize, 100_000usize);
    let mut it = args.iter();
    let number = |v: Option<&String>| -> Result<usize, String> {
        v.and_then(|v| v.parse().ok())
            .ok_or_else(|| USAGE.to_string())
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--top" => top = number(it.next())?,
            "--max" => max = number(it.next())?,
            "--export" => export = Some(it.next().ok_or(USAGE)?.into()),
            _ if criteria.is_none() && !arg.starts_with("--") => criteria = Some(arg),
            _ if name.is_none() && !arg.starts_with("--") => name = Some(arg),
            _ => return Err(USAGE.to_string()),
        }
    }
    let (criteria, name) = (criteria.ok_or(USAGE)?, name.ok_or(USAGE)?);
    let export = match export {
        Some(e) => e,
        None => swrayon::default_export()?,
    };
    let account = swrayon::export::load(&export)?;
    let bestiary = swrayon::bestiary::Bestiary::load(BESTIARY)?;
    let skills = swrayon::skills::Skills::load(SKILLS)?;
    let dungeons = swrayon::dungeons::Dungeons::bundled();
    let raw = swrayon::config::read(criteria)?;
    let config =
        swrayon::config::resolve(&raw, &account, &bestiary, Some(&skills), Some(&dungeons))
            .map_err(|e| format!("{criteria} : {e}"))?;
    // La première cible de ce nom (celle de sa première équipe).
    let t = config
        .targets
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(name.trim()))
        .ok_or_else(|| format!("No [[monster]] named {name} in {criteria}"))?;
    let (m, c) = (&t.monster, &t.criteria);
    let pool = swrayon::assign::pool(&account, &config);
    let (artifacts, relics) = swrayon::assign::gear_pool(&account, &config);
    let gear = swrayon::search::GearPool {
        artifacts: &artifacts,
        relics: &relics,
    };
    let by_id: std::collections::HashMap<u64, &swrayon::export::Rune> =
        account.runes.iter().map(|r| (r.id, r)).collect();

    println!(
        "{}: builds alone, best score first (no speed tune, cut or kill; pool of {} runes)",
        t.name,
        pool.len()
    );
    let start = Instant::now();
    let mut count = 0usize;
    let mut speeds: std::collections::BTreeMap<u32, usize> = Default::default();
    for build in swrayon::search::Builds::new(m, &pool, &gear, c).take(max) {
        count += 1;
        let runes: Vec<&swrayon::export::Rune> = build.runes.iter().map(|id| by_id[id]).collect();
        let speed = swrayon::assign::combat_speed(m, &runes, c);
        *speeds.entry(speed as u32).or_default() += 1;
        if count > top {
            continue;
        }
        let loadout = gear.loadout(&build);
        let score = swrayon::search::build_score(m, &runes, &loadout, c);
        let sheet = stats::sheet_with_gear(m, &runes, &loadout);
        let joker = stats::intangible_set(&runes);
        let sets: Vec<&str> = stats::active_sets(&runes, joker)
            .into_iter()
            .map(|s| stats::set_name(s).unwrap_or("?"))
            .collect();
        let line: Vec<String> = Sheet::ALL
            .into_iter()
            .map(|f| format!("{} {:.0}", f.name(), sheet[f]))
            .collect();
        let sets = if sets.is_empty() {
            "no set".to_string()
        } else {
            sets.join(", ")
        };
        println!(
            "{count:>3}. score {score:.1} · speed {speed:.0} · {sets} · {}",
            line.join(" ")
        );
        println!("     runes {:?}", build.runes);
    }
    let capped = if count == max {
        format!(" (stopped at --max {max})")
    } else {
        String::new()
    };
    println!(
        "{count} builds{capped} in {:.1} s",
        start.elapsed().as_secs_f64()
    );
    let spread: Vec<String> = speeds.iter().map(|(s, n)| format!("{s}: {n}")).collect();
    println!("By combat speed: {}", spread.join(", "));
    Ok(())
}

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
        let team = a
            .team
            .and_then(|ti| report.teams.get(ti))
            .map_or(String::new(), |t| format!(" [{}]", t.name));
        let _ = writeln!(out, "[debug] {}{team} ({}/{n})", a.name, place + 1);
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
            if !s.gear_candidates.is_empty() {
                let names = ["element artifact", "archetype artifact", "relic"];
                let gear: Vec<String> = s
                    .gear_candidates
                    .iter()
                    .zip(names)
                    .map(|((before, after), name)| format!("{name}: {before} → {after}"))
                    .collect();
                let _ = writeln!(
                    out,
                    "  gear candidates (\"none\" included, before → after dominance): {}",
                    gear.join(", ")
                );
            }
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
