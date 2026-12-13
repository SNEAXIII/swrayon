//! L'arrêt du calcul (`search::STOP`) : limite de temps, bouton Stop. Le drapeau est global au
//! processus : ce fichier est son propre binaire de test, et ses tests se sérialisent (`serial`)
//! pour qu'un arrêt ne tombe pas sur la recherche d'un autre.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use swrayon::assign;
use swrayon::bestiary::{Bestiary, Entry};
use swrayon::config;
use swrayon::export::{Account, Effect, Monster, Rune, Stat, Sub};
use swrayon::report;
use swrayon::search::{self, BuildCriteria, GearPool, STOP, SearchOutcome};
use swrayon::stats::Sheet;

static SERIAL: Mutex<()> = Mutex::new(());

/// Un test à la fois ; le drapeau retombe avant et après.
fn serial() -> Guard {
    let lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    STOP.begin_run(None);
    Guard(lock)
}

struct Guard(#[allow(dead_code)] MutexGuard<'static, ()>);

impl Drop for Guard {
    fn drop(&mut self) {
        STOP.end_run();
    }
}

fn monster(unit_id: u64, master_id: u32) -> Monster {
    Monster {
        unit_id,
        master_id,
        level: 40,
        stars: 6,
        element: 2,
        base: [10000.0, 800.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        skills: Vec::new(),
    }
}

/// `per_slot` runes par slot, des subs variés (générateur déterministe) : une recherche longue
/// quand tous les poids comptent.
fn runes(per_slot: u64) -> Vec<Rune> {
    use Stat::*;
    let subs = [Hp, HpPct, Atk, AtkPct, Def, DefPct, Spd, Cr, Cd, Res, Acc];
    let mut seed = 12345u64;
    let mut next = |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) % n as u64) as usize
    };
    let mut out = Vec::new();
    for slot in 1..=6u8 {
        for j in 0..per_slot {
            let main = match slot {
                1 => Atk,
                3 => Def,
                5 => Hp,
                _ => HpPct,
            };
            out.push(Rune {
                id: slot as u64 * 1000 + j,
                slot,
                set_id: 99,
                stars: 6,
                upgrade: 15,
                main: Effect {
                    stat: main,
                    value: 10.0,
                },
                innate: None,
                subs: (0..4)
                    .map(|_| Sub {
                        stat: subs[next(subs.len())],
                        value: 4.0 + next(20) as f64,
                        gem: false,
                        grind: 0.0,
                    })
                    .collect(),
                owner: None,
                ancient: false,
                locked: false,
                rarity: 5,
            });
        }
    }
    out
}

fn hard_criteria() -> BuildCriteria {
    let mut c = BuildCriteria::default();
    for (i, w) in [0.5, 1.0, 0.8, 1.2, 0.7, 0.9, 0.6, 0.4]
        .into_iter()
        .enumerate()
    {
        c.weights[i] = w;
    }
    for (f, v) in [
        (Sheet::Cr, 60.0),
        (Sheet::Cd, 110.0),
        (Sheet::Res, 40.0),
        (Sheet::Acc, 40.0),
    ] {
        c.min[f as usize] = Some(v);
    }
    c
}

fn run_search(per_slot: u64) -> (SearchOutcome, Duration) {
    let m = monster(1, 1);
    let pool = runes(per_slot);
    let refs: Vec<&Rune> = pool.iter().collect();
    let start = Instant::now();
    let out = search::best_build(&m, &refs, &GearPool::default(), &hard_criteria());
    (out, start.elapsed())
}

fn bestiary() -> Bestiary {
    let entry = |id, name: &str| Entry {
        com2us_id: id,
        name: name.into(),
        element: "Fire".into(),
        lead: None,
        image_filename: String::new(),
        archetype: String::new(),
    };
    Bestiary(vec![entry(1, "Alpha"), entry(2, "Beta")])
}

fn account(per_slot: u64) -> Account {
    Account {
        monsters: vec![monster(1, 1), monster(2, 2)],
        runes: runes(per_slot),
        ..Default::default()
    }
}

const TOML: &str = r#"
[[monster]]
name = "Alpha"
focus = "SPD"
priority = 1
weights = { HP = 0.5, ATK = 1, DEF = 0.8, SPD = 1.2, CR = 0.7, CD = 0.9 }

[[monster]]
name = "Beta"
focus = "SPD"
priority = 2
weights = { HP = 0.5, ATK = 1, DEF = 0.8, SPD = 1.2, CR = 0.7, CD = 0.9 }
"#;

fn config_of(account: &Account) -> config::Config {
    config::parse(TOML, account, &bestiary()).unwrap()
}

#[test]
fn deadline_already_passed_stops_at_once() {
    let _g = serial();
    STOP.begin_run(Some(0.0));
    let (out, elapsed) = run_search(24);
    assert!(matches!(&out, SearchOutcome::NoBuild { reason } if reason == search::STOPPED_REASON));
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    assert!(STOP.stopped());
    let warning = STOP.end_run().unwrap();
    assert!(warning.starts_with("run stopped after"), "{warning}");
    assert!(warning.ends_with("not proven optimal"), "{warning}");
}

#[test]
fn solver_with_a_passed_deadline_gives_no_build_and_a_report_warning() {
    let _g = serial();
    let account = account(6);
    let config = config_of(&account);
    STOP.begin_run(Some(0.0));
    let result = assign::optimize(&account, &config, None);
    let warning = STOP.end_run();
    assert_eq!(result.len(), 2);
    for a in &result {
        assert!(a.stopped);
        assert!(matches!(&a.outcome, SearchOutcome::NoBuild { reason }
            if reason == search::STOPPED_REASON));
    }
    let mut r = report::build(&account, &bestiary(), &config.teams, &result);
    r.stopped = warning;
    let text = report::render(&r);
    assert!(text.starts_with("Warning: run stopped after"), "{text}");
    assert!(
        text.contains("No build: stopped before its search"),
        "{text}"
    );
    assert!(r.monsters.iter().all(|m| m.stopped));
}

/// Arrêt au n-ième contrôle, pendant une recherche : un build trouvé (ou aucun, jamais un
/// verdict d'impossibilité), et le calcul rend la main aussitôt.
#[test]
fn stop_during_a_search_returns_what_it_has() {
    let _g = serial();
    let mut found = 0;
    for checks in [1, 2, 3, 5, 10, 50, 200] {
        STOP.begin_run(None);
        STOP.stop_after_checks(checks);
        let (out, elapsed) = run_search(40);
        let warning = STOP.end_run();
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
        match out {
            SearchOutcome::Found { .. } => found += 1,
            SearchOutcome::NoBuild { reason } => {
                assert_eq!(reason, search::STOPPED_REASON);
            }
            other => panic!("unexpected {other:?} after {checks} checks"),
        }
        // Soit le calcul a fini avant le n-ième contrôle, soit l'avertissement est là.
        if let Some(w) = warning {
            assert!(w.contains("not proven optimal"), "{w}");
        }
    }
    assert!(found > 0, "no search reached a build before the stop");
}

/// L'énumération rend ce qu'elle a déjà préparé, puis plus rien dès l'arrêt.
#[test]
fn builds_stop_yielding() {
    let _g = serial();
    let m = monster(1, 1);
    let pool = runes(6);
    let refs: Vec<&Rune> = pool.iter().collect();
    let mut builds =
        search::Builds::new(&m, &refs, &GearPool::default(), &BuildCriteria::default());
    assert!(builds.next().is_some());
    STOP.request_stop();
    assert!(builds.next().is_none());
    assert!(STOP.end_run().is_some());
}

/// Arrêt au n-ième contrôle du solveur : (arrêté ?, résultat), sans rune portée deux fois.
fn solver_stopped_at(
    account: &Account,
    config: &config::Config,
    checks: u64,
) -> (bool, Vec<assign::Assignment>) {
    STOP.begin_run(None);
    STOP.stop_after_checks(checks);
    let start = Instant::now();
    let result = assign::solve_priority(account, config, None);
    assert!(start.elapsed() < Duration::from_secs(2));
    let stopped = STOP.end_run().is_some();
    assert_eq!(result.len(), 2, "{checks} checks");
    let mut ids: Vec<u64> = result.iter().flat_map(|a| a.runes.clone()).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "a rune is worn twice after {checks} checks");
    (stopped, result)
}

/// Arrêt à divers endroits du solveur : chaque monstre a un résultat, rien n'est posé deux fois,
/// ce qui n'a pas été cherché est marqué, et un monstre arrêté en pleine recherche garde son
/// meilleur build. Le nombre de contrôles d'un calcul entier se trouve par dichotomie (il dépend
/// des threads) ; les arrêts tombent juste avant.
#[test]
fn stop_during_the_solver_keeps_what_is_placed() {
    let _g = serial();
    let account = account(40);
    let config = config_of(&account);
    let full = assign::solve_priority(&account, &config, None);
    assert!(full.iter().all(|a| !a.stopped));
    let (mut lo, mut hi) = (1u64, 4_000_000u64);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if solver_stopped_at(&account, &config, mid).0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (mut unsearched, mut kept) = (0, 0);
    for checks in (hi.saturating_sub(2000)..hi + 50).step_by(3) {
        let (stopped, result) = solver_stopped_at(&account, &config, checks);
        if !stopped {
            assert!(result.iter().all(|a| !a.stopped));
            continue;
        }
        assert!(result.iter().any(|a| a.stopped));
        unsearched += usize::from(result.iter().any(|a| {
            matches!(a.outcome, SearchOutcome::NoBuild { ref reason }
                if reason == search::STOPPED_REASON)
        }));
        // Arrêté en cours de recherche : le meilleur build en main est gardé.
        kept += usize::from(
            result
                .iter()
                .any(|a| a.stopped && matches!(a.outcome, SearchOutcome::Found { .. })),
        );
    }
    assert!(unsearched > 0, "no stop landed before a monster's search");
    assert!(kept > 0, "no stop landed mid-search with a build in hand");
}

#[test]
fn without_a_limit_results_do_not_change() {
    let _g = serial();
    let account = account(6);
    let config = config_of(&account);
    let a = assign::optimize(&account, &config, None);
    STOP.begin_run(Some(60.0));
    let b = assign::optimize(&account, &config, None);
    assert!(STOP.end_run().is_none());
    for (x, y) in a.iter().zip(&b) {
        assert!(!x.stopped && !y.stopped);
        assert_eq!(x.runes, y.runes);
        assert_eq!(format!("{:?}", x.outcome), format!("{:?}", y.outcome));
    }
}
