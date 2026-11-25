//! Stats de fiche, score et vitesse de combat : fonctions pures sur les types de l'export.
//!
//! Tout est additif pour la recherche : fiche = `fiche_stats(m, &[])` (base et artefacts),
//! plus Σ `rune_stats`, plus `set_bonus`. Le score l'est aussi : score d'un build = Σ
//! `score_gain` des runes, plus celui des bonus de set, plus celui des artefacts.

use std::ops::{Index, IndexMut};

use crate::export::{Effect, Monster, Rune, Stat};

/// Une valeur par stat de fiche, dans l'ordre de `Fiche::ALL`.
pub type Stats = [f64; 8];

/// Stat de fiche, index dans `Stats` (et dans les `[Option<f64>; 8]` des critères).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Fiche {
    Hp,
    Atk,
    Def,
    Spd,
    Cr,
    Cd,
    Res,
    Acc,
}

impl Fiche {
    pub const ALL: [Fiche; 8] = {
        use Fiche::*;
        [Hp, Atk, Def, Spd, Cr, Cd, Res, Acc]
    };

    /// Nom dans le TOML et le rapport.
    pub fn name(self) -> &'static str {
        ["HP", "ATK", "DEF", "SPD", "CR", "CD", "RES", "ACC"][self as usize]
    }

    pub fn from_name(name: &str) -> Option<Fiche> {
        Fiche::ALL.into_iter().find(|f| f.name() == name)
    }

    /// « stat inconnue : … (attendu : HP, ATK, …) ».
    pub fn unknown(name: &str) -> String {
        format!(
            "stat inconnue : {name} (attendu : {})",
            Fiche::ALL.map(Fiche::name).join(", ")
        )
    }
}

impl<T> Index<Fiche> for [T; 8] {
    type Output = T;
    fn index(&self, f: Fiche) -> &T {
        &self[f as usize]
    }
}

impl<T> IndexMut<Fiche> for [T; 8] {
    fn index_mut(&mut self, f: Fiche) -> &mut T {
        &mut self[f as usize]
    }
}

/// Un roll max de sub légendaire 6★ ; PV/ATK/DEF en % de la base.
const ROLL: Stats = [8.0, 8.0, 8.0, 6.0, 6.0, 7.0, 8.0, 8.0];

/// Construit des `Stats` (poids, min…) à partir de paires (nom, valeur). Absent = 0.
pub fn stats_from_names<'a>(
    pairs: impl IntoIterator<Item = (&'a str, f64)>,
) -> Result<Stats, String> {
    let mut out = [0.0; 8];
    for (name, value) in pairs {
        out[Fiche::from_name(name).ok_or_else(|| Fiche::unknown(name))?] = value;
    }
    Ok(out)
}

/// Stat de fiche touchée par un effet, et l'apport en points de fiche.
pub fn fiche(m: &Monster, stat: Stat, value: f64) -> (Fiche, f64) {
    let pct = |f: Fiche| (f, m.base[f] * value / 100.0);
    match stat {
        Stat::Hp => (Fiche::Hp, value),
        Stat::HpPct => pct(Fiche::Hp),
        Stat::Atk => (Fiche::Atk, value),
        Stat::AtkPct => pct(Fiche::Atk),
        Stat::Def => (Fiche::Def, value),
        Stat::DefPct => pct(Fiche::Def),
        Stat::Spd => (Fiche::Spd, value),
        Stat::Cr => (Fiche::Cr, value),
        Stat::Cd => (Fiche::Cd, value),
        Stat::Res => (Fiche::Res, value),
        Stat::Acc => (Fiche::Acc, value),
    }
}

/// Main stat projetée à +15 (5★ et 6★ seulement).
pub fn projected_main(rune: &Rune) -> Effect {
    if rune.upgrade >= 15 {
        return rune.main;
    }
    // ponytail: les runes anciennes prennent la même table, léger écart sur leur main stat.
    // Indexé par id d'effet (7 inutilisé).
    let table: [f64; 13] = match rune.stars {
        6 => [
            0., 2448., 63., 160., 63., 160., 63., 0., 42., 58., 80., 64., 64.,
        ],
        5 => [
            0., 2088., 51., 135., 51., 135., 51., 0., 39., 47., 65., 51., 51.,
        ],
        _ => return rune.main,
    };
    Effect {
        stat: rune.main.stat,
        value: table[rune.main.stat as usize],
    }
}

/// Apport d'une rune (projetée à +15) aux stats de fiche, hors bonus de set.
/// À précalculer une fois par rune et par monstre.
pub fn rune_stats(m: &Monster, rune: &Rune) -> Stats {
    let mut out = [0.0; 8];
    let main = projected_main(rune);
    let effects = std::iter::once((main.stat, main.value))
        .chain(rune.innate.map(|e| (e.stat, e.value)))
        .chain(rune.subs.iter().map(|s| (s.stat, s.value)));
    for (stat, value) in effects {
        let (i, v) = fiche(m, stat, value);
        out[i] += v;
    }
    out
}

/// (id, nom, pièces).
// ponytail: les bonus d'équipe de Fight, Determination, Enhance, Accuracy et Tolerance sont
// ignorés ; Intangible ne complète aucun set (pas de joker).
pub const SETS: &[(u8, &str, usize)] = &[
    (1, "Energy", 2),
    (2, "Guard", 2),
    (3, "Swift", 4),
    (4, "Blade", 2),
    (5, "Rage", 4),
    (6, "Focus", 2),
    (7, "Endure", 2),
    (8, "Fatal", 4),
    (10, "Despair", 4),
    (11, "Vampire", 4),
    (13, "Violent", 4),
    (14, "Nemesis", 2),
    (15, "Will", 2),
    (16, "Shield", 2),
    (17, "Revenge", 2),
    (18, "Destroy", 2),
    (19, "Fight", 2),
    (20, "Determination", 2),
    (21, "Enhance", 2),
    (22, "Accuracy", 2),
    (23, "Tolerance", 2),
    (24, "Seal", 2),
    (25, "Intangible", 2),
];

pub fn set_id(name: &str) -> Option<u8> {
    SETS.iter()
        .find(|s| s.1.eq_ignore_ascii_case(name))
        .map(|s| s.0)
}

pub fn set_name(id: u8) -> Option<&'static str> {
    SETS.iter().find(|s| s.0 == id).map(|s| s.1)
}

/// Les sets activés, un id par activation (deux paires d'Energy → `[1, 1]`), triés par id.
pub fn active_sets(runes: &[&Rune]) -> Vec<u8> {
    let mut counts = [0usize; 256];
    for r in runes {
        counts[r.set_id as usize] += 1;
    }
    let mut out = Vec::new();
    for (id, &n) in counts.iter().enumerate().filter(|(_, n)| **n > 0) {
        let pieces = SETS.iter().find(|s| s.0 as usize == id).map_or(2, |s| s.2);
        out.extend(std::iter::repeat_n(id as u8, n / pieces));
    }
    out
}

/// Bonus de fiche des sets activés (sortie de `active_sets`).
pub fn set_bonus(m: &Monster, active: &[u8]) -> Stats {
    let mut out = [0.0; 8];
    for id in active {
        match id {
            1 => out[Fiche::Hp] += m.base[Fiche::Hp] * 0.15,
            2 => out[Fiche::Def] += m.base[Fiche::Def] * 0.15,
            3 => out[Fiche::Spd] += m.base[Fiche::Spd] * 0.25,
            4 => out[Fiche::Cr] += 12.0,
            5 => out[Fiche::Cd] += 40.0,
            6 => out[Fiche::Acc] += 20.0,
            7 => out[Fiche::Res] += 20.0,
            8 => out[Fiche::Atk] += m.base[Fiche::Atk] * 0.35,
            _ => {}
        }
    }
    out
}

/// Stats de fiche : base + artefacts + runes projetées + bonus de set.
/// `fiche_stats(m, &[])` donne la base avec artefacts.
pub fn fiche_stats(m: &Monster, runes: &[&Rune]) -> Stats {
    let mut out = m.base;
    let parts = std::iter::once(m.artifact)
        .chain(runes.iter().map(|r| rune_stats(m, r)))
        .chain(std::iter::once(set_bonus(m, &active_sets(runes))));
    for part in parts {
        for (o, p) in out.iter_mut().zip(part) {
            *o += p;
        }
    }
    out
}

/// Score d'un apport (rune, bonus de set, ou fiche − base) : Σ poids × rolls.
pub fn score_gain(m: &Monster, delta: &Stats, weights: &Stats) -> f64 {
    (0..8)
        .map(|i| {
            let points = if i <= Fiche::Def as usize {
                delta[i] / m.base[i] * 100.0
            } else {
                delta[i]
            };
            weights[i] * points / ROLL[i]
        })
        .sum()
}

/// Score d'une fiche : `score_gain` de (fiche − base).
pub fn score(m: &Monster, fiche: &Stats, weights: &Stats) -> f64 {
    let delta: Stats = std::array::from_fn(|i| fiche[i] - m.base[i]);
    score_gain(m, &delta, weights)
}

/// Rolls pondérés des subs ÷ maximum par rune (poids le plus fort × 5 + les trois suivants,
/// hors stat de la main stat). 0 si aucun poids.
pub fn efficiency(m: &Monster, runes: &[&Rune], weights: &Stats) -> f64 {
    let (mut got, mut max) = (0.0, 0.0);
    for r in runes {
        let mut subs = [0.0; 8];
        for s in &r.subs {
            let (i, v) = fiche(m, s.stat, s.value);
            subs[i] += v;
        }
        got += score_gain(m, &subs, weights);
        let main = fiche(m, r.main.stat, 0.0).0;
        let mut w: Vec<f64> = Fiche::ALL
            .into_iter()
            .filter(|&f| f != main)
            .map(|f| weights[f])
            .collect();
        w.sort_by(|a, b| b.total_cmp(a));
        max += w[0] * 5.0 + w[1..4].iter().sum::<f64>();
    }
    if max > 0.0 { got / max } else { 0.0 }
}

/// Vitesse de combat arrondie au-dessus, sans compter le bruit de flottant (1e-9) : 170,000…1
/// reste 170.
pub fn ceil_speed(x: f64) -> f64 {
    (x - 1e-9).ceil()
}

/// Ticks pour remplir la barre, sur une vitesse de combat (déjà arrondie).
// ponytail: tick à 7 % pour tous les contenus ; faux en raid (4,5 %) et en RTA (1,5 %).
pub fn ticks(speed: f64) -> u32 {
    (100.0 / (0.07 * speed)).ceil() as u32
}

/// Plus petite vitesse entière qui joue en au plus `n` ticks.
pub fn min_speed_for_ticks(n: u32) -> u32 {
    (100.0 / (0.07 * n as f64)).ceil() as u32
}
