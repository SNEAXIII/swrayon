//! Aléas du combat : l'arbre des scénarios d'un étage et leurs probabilités
//! (règles : `docs/aleas-combat.md`).
//!
//! Le moteur tire chaque aléa (un debuff allié posé ou résisté, les alliés d'une attaque groupée)
//! avec un [`Dice`]. En mode fixe, le dé donne toujours la première issue (debuff posé, alliés
//! du ` with` ou premier allié possible) : c'est [`super::simulate`], que la contrainte de kill
//! utilise. En exploration, il suit un chemin imposé (une issue par aléa, dans l'ordre où le
//! moteur les rencontre), prend la première issue au-delà, et note chaque aléa vu.
//!
//! [`odds`] parcourt l'arbre en rejouant l'étage : chaque déroulé donne un scénario (une feuille),
//! et chaque aléa vu au-delà de son chemin ouvre ses autres issues. Les chemins les plus probables
//! passent d'abord ; au-delà de `cap` scénarios, le reste est compté « non exploré ».

use std::cmp::Ordering;
use std::collections::{BTreeSet, BinaryHeap, HashMap};

use super::engine::{Fighter, Margin, Run, WaveStatus, run_with};
use super::plan::CombatPlan;
use crate::dungeons::Floor;
use crate::skills::Skills;

/// Plafond de scénarios déroulés par [`odds`].
// ponytail: pas de fusion des branches arrivées au même état (décidée dans la fiche) : chaque
// scénario rejoue tout l'étage, le plafond borne le coût.
pub const SCENARIO_CAP: usize = 100_000;

/// Scénarios ratés gardés dans [`Odds::failed`], les plus probables.
pub const FAILED_SHOWN: usize = 100;

/// Une issue d'un aléa.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub probability: f64,
    /// « Shaina: DEF↓ on Kuhn resisted ».
    pub label: String,
    /// L'issue se lit dans le résumé d'un scénario (un debuff résisté, les alliés tirés) ; un
    /// debuff posé ne s'y lit pas.
    pub notable: bool,
}

/// Un aléa rencontré et l'issue jouée.
#[derive(Debug, Clone, PartialEq)]
pub struct Draw {
    pub outcomes: Vec<Outcome>,
    pub chosen: usize,
}

/// Le dé du moteur.
#[derive(Debug, Clone, Default)]
pub struct Dice {
    explore: bool,
    path: Vec<usize>,
    draws: Vec<Draw>,
}

impl Dice {
    /// Toujours la première issue, rien n'est noté.
    pub fn fixed() -> Self {
        Dice::default()
    }

    /// Suit `path`, puis la première issue ; note chaque aléa.
    pub fn following(path: &[usize]) -> Self {
        Dice {
            explore: true,
            path: path.to_vec(),
            draws: Vec::new(),
        }
    }

    pub fn explores(&self) -> bool {
        self.explore
    }

    /// Les aléas vus, dans l'ordre.
    pub fn draws(&self) -> &[Draw] {
        &self.draws
    }

    /// Tire une issue parmi `outcomes` (probabilités > 0, de somme 1, la première étant celle du
    /// mode fixe) : son indice.
    pub(super) fn roll(&mut self, outcomes: Vec<Outcome>) -> usize {
        if !self.explore || outcomes.len() < 2 {
            return 0;
        }
        let k = self.draws.len();
        let chosen = self
            .path
            .get(k)
            .copied()
            .filter(|&c| c < outcomes.len())
            .unwrap_or(0);
        self.draws.push(Draw { outcomes, chosen });
        chosen
    }
}

/// Un scénario : un chemin complet de l'arbre.
#[derive(Debug, Clone, PartialEq)]
pub struct Scenario {
    pub probability: f64,
    /// L'issue jouée de chaque aléa, pour [`replay`].
    pub path: Vec<usize>,
    /// Les issues notables, dans l'ordre.
    pub events: Vec<String>,
    /// (vague, raison) de l'échec ; `None` si l'étage est nettoyé.
    pub failure: Option<(usize, String)>,
}

/// Les probabilités d'un étage.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Odds {
    /// Probabilité que l'étage soit nettoyé (aucune vague calculée ratée).
    pub success: f64,
    /// Par vague calculée, dans l'ordre du plan : (vague, probabilité de la nettoyer).
    pub waves: Vec<(usize, f64)>,
    /// Les scénarios ratés, du plus probable au moins probable, au plus [`FAILED_SHOWN`].
    pub failed: Vec<Scenario>,
    /// Scénarios ratés en tout.
    pub failed_count: usize,
    /// Scénarios déroulés.
    pub scenarios: usize,
    /// Probabilité des branches non déroulées (plafond atteint) ; 0 si l'arbre est complet.
    pub unexplored: f64,
    /// Les issues notables qui font rater plus souvent que la moyenne, de la plus grosse part
    /// des échecs à la plus petite.
    pub causes: Vec<Cause>,
}

/// Une issue notable et ce qu'elle fait au verdict.
#[derive(Debug, Clone, PartialEq)]
pub struct Cause {
    /// « Shaina: DEF↓ on Ancient Punisher resisted ».
    pub event: String,
    /// Probabilité qu'elle arrive (au moins une fois) dans un scénario.
    pub probability: f64,
    /// Probabilité que l'étage rate quand elle arrive.
    pub failure: f64,
}

/// Une branche à dérouler : son chemin imposé et sa probabilité.
struct Pending {
    probability: f64,
    path: Vec<usize>,
}

impl PartialEq for Pending {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Pending {}

impl PartialOrd for Pending {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Pending {
    /// La plus probable d'abord, puis le chemin le plus court (déterministe).
    fn cmp(&self, other: &Self) -> Ordering {
        self.probability
            .total_cmp(&other.probability)
            .then_with(|| other.path.cmp(&self.path))
    }
}

/// Déroule l'arbre des scénarios de `plan` sur `floor`, au plus `cap` scénarios.
pub fn odds(
    plan: &CombatPlan,
    allies: &[Fighter],
    floor: &Floor,
    skills: &Skills,
    cap: usize,
) -> Odds {
    let mut out = Odds::default();
    let mut cleared: Vec<(usize, f64)> = Vec::new();
    // Par issue notable : (probabilité des scénarios où elle arrive, part ratée).
    let mut events: HashMap<String, (f64, f64)> = HashMap::new();
    let mut explored = 0.0;
    let mut heap = BinaryHeap::from([Pending {
        probability: 1.0,
        path: Vec::new(),
    }]);
    while out.scenarios < cap {
        let Some(branch) = heap.pop() else { break };
        let mut dice = Dice::following(&branch.path);
        let run = run_with(plan, allies, floor, skills, &mut dice);
        let draws = dice.draws;
        // Les autres issues des aléas vus au-delà du chemin imposé.
        let mut prefix = 1.0;
        for (k, d) in draws.iter().enumerate() {
            if k >= branch.path.len() {
                for (alt, o) in d.outcomes.iter().enumerate().skip(1) {
                    let mut path: Vec<usize> = draws[..k].iter().map(|d| d.chosen).collect();
                    path.push(alt);
                    heap.push(Pending {
                        probability: prefix * o.probability,
                        path,
                    });
                }
            }
            prefix *= d.outcomes[d.chosen].probability;
        }
        let probability = prefix;
        out.scenarios += 1;
        explored += probability;
        // La variance des coups alliés : chaque vague nettoyée (à la variance moyenne) passe avec
        // la probabilité que tous ses objectifs meurent quand même.
        let mut alive = 1.0;
        let mut risk: Option<(usize, f64, &[Margin])> = None;
        for w in &run.waves {
            if w.status != WaveStatus::Cleared {
                continue;
            }
            let p = clear_chance(&w.margins);
            if risk.is_none_or(|(_, worst, _)| p < worst) {
                risk = Some((w.wave, p, &w.margins));
            }
            alive *= p;
            match cleared.iter_mut().find(|(n, _)| *n == w.wave) {
                Some((_, c)) => *c += probability * alive,
                None => cleared.push((w.wave, probability * alive)),
            }
        }
        let failure = run.waves.iter().find_map(|w| match &w.status {
            WaveStatus::Failed(f) => Some((w.wave, f.to_string())),
            _ => None,
        });
        // La part ratée de ce scénario : tout s'il rate à la variance moyenne, sinon ce que la
        // variance fait rater.
        let (cleared_part, failed_part) = if failure.is_some() {
            (0.0, probability)
        } else {
            (probability * alive, probability * (1.0 - alive))
        };
        let events_of = || -> Vec<String> {
            draws
                .iter()
                .map(|d| &d.outcomes[d.chosen])
                .filter(|o| o.notable)
                .map(|o| o.label.clone())
                .collect()
        };
        let seen: BTreeSet<&str> = draws
            .iter()
            .map(|d| &d.outcomes[d.chosen])
            .filter(|o| o.notable)
            .map(|o| o.label.as_str())
            .collect();
        for label in seen {
            let e = events.entry(label.to_string()).or_default();
            e.0 += probability;
            e.1 += failed_part;
        }
        out.success += cleared_part;
        let failure = match failure {
            Some(f) => Some(f),
            // Raté seulement par la variance, au-delà d'une chance sur un milliard.
            None if failed_part > probability * 1e-9 => risk.map(|(wave, _, margins)| {
                (wave, format!("low damage rolls: {}", margins_text(margins)))
            }),
            None => None,
        };
        let Some(failure) = failure else { continue };
        out.failed_count += 1;
        out.failed.push(Scenario {
            probability: failed_part,
            path: draws.iter().map(|d| d.chosen).collect(),
            events: events_of(),
            failure: Some(failure),
        });
        if out.failed.len() > 2 * FAILED_SHOWN {
            keep_most_probable(&mut out.failed);
        }
    }
    keep_most_probable(&mut out.failed);
    // Une issue « cause » l'échec si l'étage rate plus souvent avec elle qu'en moyenne.
    let failing = explored - out.success;
    let mut causes: Vec<(f64, Cause)> = events
        .into_iter()
        .filter(|(_, (_, failed))| *failed > 0.0)
        .map(|(event, (total, failed))| {
            let cause = Cause {
                event,
                probability: total,
                failure: failed / total,
            };
            (failed, cause)
        })
        .filter(|(_, c)| explored > 0.0 && c.failure > failing / explored + 1e-12)
        .collect();
    causes.sort_by(|(a, x), (b, y)| b.total_cmp(a).then_with(|| x.event.cmp(&y.event)));
    out.causes = causes.into_iter().map(|(_, c)| c).collect();
    out.unexplored = (1.0 - explored).max(0.0);
    if heap.is_empty() {
        out.unexplored = 0.0;
    }
    // Les vagues calculées, dans l'ordre du plan ; une vague jamais nettoyée vaut 0.
    out.waves = plan
        .waves
        .iter()
        .filter(|w| w.sequence.is_some())
        .map(|w| {
            let p = cleared
                .iter()
                .find(|(n, _)| *n == w.wave)
                .map_or(0.0, |(_, p)| *p);
            (w.wave, p)
        })
        .collect();
    out
}

/// Probabilité que tous les ennemis de l'objectif meurent malgré la variance des coups alliés :
/// pour chacun, la loi normale de ses dégâts reçus (moyenne : ceux du déroulé, écart type
/// `sigma`) dépasse ses PV, soit Φ(marge / sigma). Les ennemis sont pris indépendants.
// ponytail: un ennemi est jugé sur le coup qui l'a tué dans le déroulé moyen ; s'il survivait à
// ce coup, un coup suivant de la séquence pourrait encore le tuer, ce qui n'est pas compté (pire
// cas). Une vague ratée au déroulé moyen reste ratée, même à quelques PV.
pub fn clear_chance(margins: &[Margin]) -> f64 {
    margins
        .iter()
        .map(|m| {
            if m.sigma > 0.0 {
                normal_cdf(m.margin / m.sigma)
            } else if m.margin >= 0.0 {
                1.0
            } else {
                0.0
            }
        })
        .product()
}

/// « Small Crystal 1 +490 ±80, Small Crystal 2 +490 ±80 ».
pub fn margins_text(margins: &[Margin]) -> String {
    margins
        .iter()
        .map(|m| format!("{} {:+.0} ±{:.0}", m.enemy, m.margin, m.sigma))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Φ(x), la fonction de répartition de la loi normale centrée réduite.
pub fn normal_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

/// erfc(x) (Numerical Recipes, `erfcc` : erreur relative sous 1,2e-7, queues comprises).
fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let poly = -z * z - 1.265_512_23
        + t * (1.000_023_68
            + t * (0.374_091_96
                + t * (0.096_784_18
                    + t * (-0.186_288_06
                        + t * (0.278_868_07
                            + t * (-1.135_203_98
                                + t * (1.488_515_87 + t * (-0.822_152_23 + t * 0.170_872_77))))))));
    let r = t * poly.exp();
    if x >= 0.0 { r } else { 2.0 - r }
}

/// Trie les scénarios ratés du plus probable au moins probable et garde les [`FAILED_SHOWN`]
/// premiers.
fn keep_most_probable(failed: &mut Vec<Scenario>) {
    failed.sort_by(|a, b| {
        b.probability
            .total_cmp(&a.probability)
            .then_with(|| a.path.cmp(&b.path))
    });
    failed.truncate(FAILED_SHOWN);
}

/// Rejoue le scénario `path` (celui d'un [`Scenario`]) : le déroulé de la frise.
pub fn replay(
    plan: &CombatPlan,
    allies: &[Fighter],
    floor: &Floor,
    skills: &Skills,
    path: &[usize],
) -> Run {
    run_with(plan, allies, floor, skills, &mut Dice::following(path))
}

/// « 97.75 % », « 0.02 % », « < 0.01 % ».
pub fn percent(p: f64) -> String {
    let pct = p * 100.0;
    if pct > 0.0 && pct < 0.01 {
        "< 0.01 %".to_string()
    } else {
        let s = format!("{pct:.2}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        format!("{s} %")
    }
}

impl Odds {
    /// Le résumé : « Floor cleared 97.75 % (wave 2: 100 %, wave 4: 97.75 %) », plus la part non
    /// explorée.
    pub fn summary(&self) -> String {
        let waves: Vec<String> = self
            .waves
            .iter()
            .map(|(w, p)| format!("wave {w}: {}", percent(*p)))
            .collect();
        let mut out = format!("Floor cleared {}", percent(self.success));
        if !waves.is_empty() {
            out.push_str(&format!(" ({})", waves.join(", ")));
        }
        if self.unexplored > 0.0 {
            out.push_str(&format!(
                "; {} not explored (cap of {} scenarios)",
                percent(self.unexplored),
                self.scenarios
            ));
        }
        out
    }
}

impl Cause {
    /// « Shaina: DEF↓ on Kuhn resisted: 15 % of runs, then fails 45 % ».
    pub fn text(&self) -> String {
        format!(
            "{}: {} of runs, then fails {}",
            self.event,
            percent(self.probability),
            percent(self.failure)
        )
    }
}

impl Scenario {
    /// « 2.25 %: wave 4: sequence over, still alive: … — Shaina: DEF↓ on … resisted ».
    pub fn text(&self) -> String {
        let failure = match &self.failure {
            Some((w, f)) => format!("wave {w}: {f}"),
            None => "cleared".to_string(),
        };
        let mut out = format!("{}: {failure}", percent(self.probability));
        if !self.events.is_empty() {
            out.push_str(&format!(" — {}", self.grouped_events().join("; ")));
        }
        out
    }

    /// Les issues notables, chacune une fois dans l'ordre de sa première apparition, « ×3 » si
    /// elle revient.
    pub fn grouped_events(&self) -> Vec<String> {
        let mut seen: Vec<(&str, usize)> = Vec::new();
        for e in &self.events {
            match seen.iter_mut().find(|(s, _)| *s == e.as_str()) {
                Some((_, n)) => *n += 1,
                None => seen.push((e, 1)),
            }
        }
        seen.into_iter()
            .map(|(e, n)| {
                if n > 1 {
                    format!("{e} ×{n}")
                } else {
                    e.to_string()
                }
            })
            .collect()
    }
}

/// Le texte des probabilités pour la CLI : résumé, puis les `shown` scénarios ratés les plus
/// probables.
pub fn render_odds(odds: &Odds, shown: usize) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    if odds.scenarios <= 1 && odds.failed.is_empty() && odds.success >= 1.0 {
        let _ = writeln!(out, "Random events: none, and no damage roll can fail");
        return out;
    }
    let _ = writeln!(
        out,
        "Random events and damage rolls: {} scenarios. {}",
        odds.scenarios,
        odds.summary()
    );
    if odds.failed.is_empty() {
        return out;
    }
    if !odds.causes.is_empty() {
        let _ = writeln!(
            out,
            "What makes it fail (largest share of the failures first):"
        );
        for c in odds.causes.iter().take(shown) {
            let _ = writeln!(out, "  {}", c.text());
        }
    }
    let _ = writeln!(
        out,
        "Failed scenarios ({} in all), most likely first:",
        odds.failed_count
    );
    for s in odds.failed.iter().take(shown) {
        let _ = writeln!(out, "  {}", s.text());
    }
    out
}
