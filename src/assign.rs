//! Répartition des runes entre les monstres des critères.

use std::collections::HashMap;

use crate::config::{self, Config};
use crate::export::{Account, Monster, Rune};
use crate::search::{self, Criteria, RuneId, SearchOutcome};
use crate::stats::{self, SPD};

#[derive(Debug, Clone)]
pub struct Assignment {
    pub unit_id: u64,
    pub name: String,
    pub outcome: SearchOutcome,
    /// Critères passés à `best_build`, speed tunes compris (`lead_spd_pct` y est).
    pub criteria: Criteria,
    /// Runes portées à la fin : le build si `Found`, sinon les runes actuelles encore libres.
    pub runes: Vec<RuneId>,
}

/// Vitesse de combat : SPD de fiche (runes projetées, sets) plus le lead.
pub fn combat_speed(m: &Monster, runes: &[&Rune], lead_pct: f64) -> f64 {
    stats::fiche_stats(m, runes)[SPD] + m.spd * lead_pct / 100.0
}

/// Runes `upgrade >= seuil`, hors runes des monstres exclus.
pub fn pool<'a>(account: &'a Account, config: &Config) -> Vec<&'a Rune> {
    account
        .runes
        .iter()
        .filter(|r| r.upgrade >= config.threshold)
        .filter(|r| !r.owner.is_some_and(|o| config.excluded.contains(&o)))
        .collect()
}

/// Mode glouton : par priorité croissante, chaque monstre prend son meilleur build parmi les
/// runes restantes. Résultat dans l'ordre de traitement.
pub fn greedy(account: &Account, config: &Config) -> Vec<Assignment> {
    let by_id: HashMap<u64, &Rune> = account.runes.iter().map(|r| (r.id, r)).collect();
    let mut pool = pool(account, config);
    let mut taken: Vec<RuneId> = Vec::new();
    // Vitesse de combat des monstres déjà traités.
    let mut speeds: HashMap<u64, f64> = HashMap::new();
    let mut order: Vec<_> = config.targets.iter().collect();
    order.sort_by_key(|t| t.priority);

    let mut out = Vec::with_capacity(order.len());
    for t in order {
        let m = &t.monster;
        let mut criteria = t.criteria.clone();
        // ponytail: une contrainte dont l'autre côté n'est pas encore runé est ignorée ici ;
        // le mode équilibré revérifie tout (`config.teams`).
        for st in t.team.iter().flat_map(|&i| &config.teams[i].speed_tunes) {
            if st.faster == m.unit_id
                && let Some(s) = speeds.get(&st.slower)
            {
                config::tighten_min(&mut criteria, s + st.gap);
            }
            if st.slower == m.unit_id
                && let Some(s) = speeds.get(&st.faster)
            {
                config::tighten_max(&mut criteria, s - st.gap);
            }
        }

        let outcome = search::best_build(m, &pool, &criteria);
        let runes: Vec<RuneId> = match &outcome {
            SearchOutcome::Found { runes, .. } => runes.to_vec(),
            // Il garde ses runes actuelles, sauf celles déjà prises par un plus prioritaire.
            _ => account
                .runes
                .iter()
                .filter(|r| r.owner == Some(m.unit_id) && !taken.contains(&r.id))
                .map(|r| r.id)
                .collect(),
        };
        pool.retain(|r| !runes.contains(&r.id));
        taken.extend(&runes);
        let worn: Vec<&Rune> = runes.iter().map(|id| by_id[id]).collect();
        speeds.insert(m.unit_id, combat_speed(m, &worn, criteria.lead_spd_pct));

        out.push(Assignment {
            unit_id: m.unit_id,
            name: t.name.clone(),
            outcome,
            criteria,
            runes,
        });
    }
    out
}
