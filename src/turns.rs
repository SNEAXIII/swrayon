//! Simulateur de tours d'une équipe face à ses ennemis (règles : `docs/tours.md`), d'après
//! `calculations.js` de GAC.

use serde::Serialize;

use crate::config::Team;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TurnOrder {
    /// (tick, nom) de chaque tour, du tick 1 jusqu'à ce que chaque allié ait joué.
    pub turns: Vec<(u32, String)>,
    /// « tick N : <ennemi> joue avant <allié> » pour le premier cut.
    pub cut: Option<String>,
}

/// Garde-fou : un allié à vitesse nulle ne jouerait jamais.
const MAX_TICKS: u32 = 2_000;
/// Barre pleine, en centièmes de pourcent : les barres restent entières, et une égalité exacte
/// n'est pas tranchée par le bruit des flottants. Un tick donne 7 × vitesse.
const FULL: u64 = 10_000;

/// Rejoue les ticks : `speeds` donne (nom, vitesse de combat) de chaque membre, dans l'ordre de
/// `team.members`. Les ennemis s'appellent « Ennemi 1 (169) ».
// ponytail: full boosts seulement, tick à 7 % ; pas de boost partiel, de buff de vitesse ni de
// retrait de barre.
pub fn simulate(team: &Team, speeds: &[(String, u32)]) -> TurnOrder {
    let allies = speeds.len();
    // Alliés d'abord, puis ennemis : l'ordre des index départage les égalités.
    let units: Vec<(String, u64)> = speeds
        .iter()
        .map(|(n, s)| (n.clone(), *s as u64))
        .chain(
            team.enemies
                .iter()
                .enumerate()
                .map(|(i, &s)| (format!("Ennemi {} ({s})", i + 1), s as u64)),
        )
        .collect();
    let position = |unit_id: u64| team.members.iter().position(|&m| m == unit_id);

    let mut bars = vec![0u64; units.len()];
    let mut boost = vec![0u64; units.len()];
    let mut last: Option<usize> = None;
    let mut played = vec![false; allies];
    let mut turns = Vec::new();
    let mut cut = None;
    for tick in 1..=MAX_TICKS {
        for (i, (_, speed)) in units.iter().enumerate() {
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
        turns.push((tick, units[actor].0.clone()));
        if actor < allies {
            played[actor] = true;
            if played.iter().all(|&p| p) {
                break;
            }
            for b in team
                .boosts
                .iter()
                .filter(|b| position(b.booster) == Some(actor))
            {
                match b.target {
                    Some(t) => position(t).into_iter().for_each(|t| boost[t] += FULL),
                    // « tous » : sa propre barre repart de 0 après son tour, comme en jeu.
                    None => (0..allies)
                        .filter(|&t| t != actor)
                        .for_each(|t| boost[t] += FULL),
                }
            }
        } else if cut.is_none() && played.contains(&true) {
            let waiting = played.iter().position(|&p| !p).map_or("", |a| &units[a].0);
            cut = Some(format!(
                "tick {tick} : {} joue avant {waiting}",
                units[actor].0
            ));
        }
    }
    TurnOrder { turns, cut }
}
