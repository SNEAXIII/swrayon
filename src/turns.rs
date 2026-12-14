//! Simulateur de tours d'une équipe face à ses ennemis (règles : `docs/tours.md`), d'après
//! `calculations.js` de GAC.

use serde::Serialize;

use crate::config::Team;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TurnOrder {
    /// (tick, nom) de chaque tour, du tick 1 jusqu'à ce que chaque allié ait joué et que les
    /// tours boostés dus soient joués.
    pub turns: Vec<(u32, String)>,
    /// Le premier cut : « tick N : <ennemi> joue avant <allié> », ou « boost de <booster>
    /// décalé : <X> joue avant <cible> » quand la cible d'un full boost ne joue pas juste après.
    pub cut: Option<String>,
    /// Pour `--debug` : une ligne par tick où quelqu'un joue, barres en % et boosts donnés.
    #[serde(skip)]
    pub trace: Vec<String>,
}

/// Garde-fou : un allié à vitesse nulle ne jouerait jamais.
const MAX_TICKS: u32 = 2_000;
/// Barre pleine, en centièmes de pourcent : les barres restent entières, et une égalité exacte
/// n'est pas tranchée par le bruit des flottants. Un tick donne 7 × vitesse.
const FULL: u64 = 10_000;

/// Rejoue les ticks : `speeds` donne (nom, vitesse de combat) de chaque membre, dans l'ordre de
/// `team.members`. Les ennemis s'appellent « Ennemi 1 (169) ».
pub fn simulate(team: &Team, speeds: &[(String, u32)]) -> TurnOrder {
    let names: Vec<String> = speeds
        .iter()
        .map(|(n, _)| n.clone())
        .chain(
            team.enemies
                .iter()
                .enumerate()
                .map(|(i, s)| format!("Enemy {} ({s})", i + 1)),
        )
        .collect();
    let speeds: Vec<u32> = speeds.iter().map(|s| s.1).collect();
    play(team, &speeds, Some(&names))
}

/// Aucun cut, boost décalé compris : `simulate` sans noms ni trace, arrêtée au premier cut.
/// Sans ennemi ni boost, toujours vrai.
pub fn cut_free(team: &Team, speeds: &[u32]) -> bool {
    team.enemies.is_empty() && team.boosts.is_empty() && team.opens == 0
        || play(team, speeds, None).cut.is_none()
}

/// Le simulateur. Sans `names`, ni tours ni trace, et il s'arrête au premier cut (vide).
// ponytail: full boosts seulement, tick à 7 % ; pas de boost partiel, de buff de vitesse ni de
// retrait de barre.
fn play(team: &Team, speeds: &[u32], names: Option<&[String]>) -> TurnOrder {
    let allies = speeds.len();
    // Alliés d'abord, puis ennemis : l'ordre des index départage les égalités.
    let units: Vec<u64> = speeds
        .iter()
        .chain(&team.enemies)
        .map(|&s| s as u64)
        .collect();
    let name = |i: usize| names.map_or("", |n| n[i].as_str());
    let position = |unit_id: u64| team.members.iter().position(|&m| m == unit_id);

    let mut bars = vec![0u64; units.len()];
    let mut boost = vec![0u64; units.len()];
    let mut last: Option<usize> = None;
    let mut played = vec![false; allies];
    // (cible, booster) des full boosts donnés dont la cible n'a pas encore rejoué : elle doit
    // jouer juste après son booster. Un monstre qui se boost lui-même (Luna) n'en fait pas
    // partie : il rejoue quand sa barre passe devant, comme dans la chaîne de GAC.
    let mut due: Vec<(usize, usize)> = Vec::new();
    let mut turns = Vec::new();
    let mut cut = None;
    let mut trace = Vec::new();
    // Une vague `before_enemies` : rien ne bouge les barres avant le premier tour, donc le plus
    // rapide joue d'abord, l'allié à égalité. Le plus rapide des alliés doit tenir l'ennemi.
    let fastest = (0..allies).rev().max_by_key(|&i| speeds[i]);
    if let Some(f) = fastest.filter(|&f| speeds[f] < team.opens) {
        cut = Some(format!(
            "an enemy at {} SPD plays before {}",
            team.opens,
            name(f)
        ));
        if names.is_none() {
            return TurnOrder { turns, cut, trace };
        }
    }
    for tick in 1..=MAX_TICKS {
        for (i, speed) in units.iter().enumerate() {
            if last == Some(i) {
                bars[i] = 0;
            }
            bars[i] += 7 * speed + std::mem::take(&mut boost[i]);
        }
        // La barre la plus haute à 100 ou plus ; à égalité, le premier index.
        last = (0..units.len())
            .filter(|&i| bars[i] >= FULL)
            .reduce(|b, i| if bars[i] > bars[b] { i } else { b });
        let Some(actor) = last else { continue };
        let mut line = String::new();
        if names.is_some() {
            turns.push((tick, name(actor).to_string()));
            let barres: Vec<String> = (0..units.len())
                .map(|i| format!("{} {:.1} %", name(i), bars[i] as f64 / 100.0))
                .collect();
            line = format!("tick {tick}: {} plays — {}", name(actor), barres.join(", "));
        }

        if actor >= allies && cut.is_none() && played.contains(&true) && played.contains(&false) {
            let waiting = played.iter().position(|&p| !p).map_or("", name);
            cut = Some(format!(
                "tick {tick}: {} plays before {waiting}",
                name(actor)
            ));
        }
        if let Some(k) = due.iter().position(|d| d.0 == actor) {
            due.remove(k);
        } else if let Some(&(target, booster)) = due.first()
            && cut.is_none()
        {
            cut = Some(format!(
                "{}'s boost delayed: {} plays before {}",
                name(booster),
                name(actor),
                name(target)
            ));
        }
        if cut.is_some() && names.is_none() {
            break;
        }
        if actor < allies {
            // Chaîne finie avant ce tour : ses boosts ne sont plus dus (deux alliés qui se
            // boostent l'un l'autre tourneraient sinon jusqu'à MAX_TICKS).
            let chained = played.contains(&false);
            played[actor] = true;
            for b in team
                .boosts
                .iter()
                .filter(|b| position(b.booster) == Some(actor))
            {
                let targets: Vec<usize> = match b.target {
                    Some(t) => position(t).into_iter().collect(),
                    // « tous » : sa propre barre repart de 0 après son tour, comme en jeu.
                    None => (0..allies).filter(|&t| t != actor).collect(),
                };
                for t in targets {
                    boost[t] += FULL;
                    if t != actor && chained {
                        due.push((t, actor));
                    }
                    if names.is_some() {
                        line += &format!(" ; boost → {}", name(t));
                    }
                }
            }
        }
        if names.is_some() {
            trace.push(line);
        }
        if played.iter().all(|&p| p) && due.is_empty() {
            break;
        }
    }
    TurnOrder { turns, cut, trace }
}
