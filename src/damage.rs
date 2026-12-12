//! La formule des dégâts d'un coup, la seule du dépôt (modèle swcalc.cz) : `derived` (le `DMG` de
//! l'optimiseur) et `combat::damage` (le simulateur) l'appellent toutes les deux.
//!
//! `(formule × coups × (1 + montées + part de crit) × (1 + DMG%) × facteur de DEF × variance)
//! plus dégâts en plus × coups`. Les montées de skill sont additives avec le CD dans le même
//! terme ; les dégâts en plus ne passent ni par le crit, ni par la DEF, ni par la variance.
//! L'écrasement (moins 30 %), la marque et le plancher restent dans le code de combat.

/// Part des dégâts qui passent la DEF : `1000 / (1142 + 3,572 × DEF)`.
pub fn def_factor(def: f64) -> f64 {
    1000.0 / (1142.0 + 3.572 * def)
}

/// Un coup critique ou non, ou la moyenne.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Crit {
    /// Jamais critique : le terme de crit vaut 0.
    Never,
    /// Toujours critique : le terme de crit vaut le CD.
    Always,
    /// Espérance, CR en fraction (0 à 1) : le terme de crit vaut `CR × CD`.
    Expected(f64),
}

/// Tout ce qu'il faut pour un coup (tous les coups du skill ensemble).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitInput {
    /// Valeur de la formule du skill, avant tout multiplicateur.
    pub formula: f64,
    /// Σ des montées « Damage » du skill, en fraction (0,2 pour +20 %).
    pub skillups: f64,
    /// Nombre de coups.
    pub hits: u32,
    pub crit: Crit,
    /// CD du monstre plus CD d'artefacts, en fraction (1,5 pour 150 %).
    pub crit_dmg: f64,
    /// Dégâts infligés en plus : élément, Conquest, en fraction.
    pub dmg_pct: f64,
    pub target_def: f64,
    /// Variance du coup (0,972 allié, 1,028 ennemi, 1 sans variance).
    pub variance: f64,
    /// Dégâts en plus, par coup.
    pub additional: f64,
}

/// Les dégâts d'un coup, avant écrasement, marque et plancher.
pub fn hit(h: &HitInput) -> f64 {
    let crit_part = match h.crit {
        Crit::Never => 0.0,
        Crit::Always => h.crit_dmg,
        Crit::Expected(cr) => cr * h.crit_dmg,
    };
    let hits = f64::from(h.hits);
    h.formula
        * hits
        * (1.0 + h.skillups + crit_part)
        * (1.0 + h.dmg_pct)
        * def_factor(h.target_def)
        * h.variance
        + h.additional * hits
}

/// Bonus de CR de l'élément de `attacker` contre `target` (noms SWARFARM) : +15, −15 ou 0 (Pure
/// neutre ; Lumière et Ténèbres s'avantagent l'une l'autre).
pub fn element_cr(attacker: &str, target: &str) -> f64 {
    use crate::config::element_beats;
    match (
        element_beats(attacker, target),
        element_beats(target, attacker),
    ) {
        (true, _) => crate::combat::ELEMENT_CR,
        (false, true) => -crate::combat::ELEMENT_CR,
        _ => 0.0,
    }
}
