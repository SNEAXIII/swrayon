//! Stats de fiche, score et vitesse de combat : fonctions pures sur les types de l'export.
//!
//! Tout est additif pour la recherche : fiche = `sheet_stats(m, &[], None)` (base et artefacts),
//! plus Σ `rune_stats`, plus `set_bonus`. Le score l'est aussi : score d'un build = Σ
//! `score_gain` des runes, plus celui des bonus de set, plus celui des artefacts.

use std::ops::{Index, IndexMut};

use crate::export::{Effect, Monster, Rune, Stat};
use crate::gear::Loadout;

/// Une valeur par stat de fiche, dans l'ordre de `Sheet::ALL`.
pub type Stats = [f64; 8];

/// Stat de fiche, index dans `Stats` (et dans les `[Option<f64>; 8]` des critères).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Sheet {
    Hp,
    Atk,
    Def,
    Spd,
    Cr,
    Cd,
    Res,
    Acc,
}

impl Sheet {
    pub const ALL: [Sheet; 8] = {
        use Sheet::*;
        [Hp, Atk, Def, Spd, Cr, Cd, Res, Acc]
    };

    /// Nom dans le TOML et le rapport.
    pub fn name(self) -> &'static str {
        ["HP", "ATK", "DEF", "SPD", "CR", "CD", "RES", "ACC"][self as usize]
    }

    pub fn from_name(name: &str) -> Option<Sheet> {
        Sheet::ALL.into_iter().find(|f| f.name() == name)
    }

    /// « stat inconnue : … (attendu : HP, ATK, …) ».
    pub fn unknown(name: &str) -> String {
        format!(
            "unknown stat: {name} (expected: {})",
            Sheet::ALL.map(Sheet::name).join(", ")
        )
    }
}

impl<T> Index<Sheet> for [T; 8] {
    type Output = T;
    fn index(&self, f: Sheet) -> &T {
        &self[f as usize]
    }
}

impl<T> IndexMut<Sheet> for [T; 8] {
    fn index_mut(&mut self, f: Sheet) -> &mut T {
        &mut self[f as usize]
    }
}

/// Un roll max de sub légendaire 6★ ; PV/ATK/DEF en % de la base.
pub const ROLL: Stats = [8.0, 8.0, 8.0, 6.0, 6.0, 7.0, 8.0, 8.0];

/// Construit des `Stats` (poids, min…) à partir de paires (nom, valeur). Absent = 0.
pub fn stats_from_names<'a>(
    pairs: impl IntoIterator<Item = (&'a str, f64)>,
) -> Result<Stats, String> {
    let mut out = [0.0; 8];
    for (name, value) in pairs {
        out[Sheet::from_name(name).ok_or_else(|| Sheet::unknown(name))?] = value;
    }
    Ok(out)
}

/// Stat de fiche touchée par un effet, et l'apport en points de fiche.
pub fn effect_points(m: &Monster, stat: Stat, value: f64) -> (Sheet, f64) {
    let pct = |f: Sheet| (f, m.base[f] * value / 100.0);
    match stat {
        Stat::Hp => (Sheet::Hp, value),
        Stat::HpPct => pct(Sheet::Hp),
        Stat::Atk => (Sheet::Atk, value),
        Stat::AtkPct => pct(Sheet::Atk),
        Stat::Def => (Sheet::Def, value),
        Stat::DefPct => pct(Sheet::Def),
        Stat::Spd => (Sheet::Spd, value),
        Stat::Cr => (Sheet::Cr, value),
        Stat::Cd => (Sheet::Cd, value),
        Stat::Res => (Sheet::Res, value),
        Stat::Acc => (Sheet::Acc, value),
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
        let (i, v) = effect_points(m, stat, value);
        out[i] += v;
    }
    out
}

/// (id, nom, pièces).
// ponytail: les bonus d'équipe d'Accuracy et Tolerance sont ignorés ; Fight, Determination et
// Enhance comptent pour les stats de combat de l'équipe (`config`), d'après les sets imposés.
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

/// Le set joker : une rune Intangible compte comme une pièce d'un autre set. Un build n'en porte
/// qu'une ; elle ne forme jamais de set à elle seule.
pub const INTANGIBLE: u8 = 25;

pub fn set_id(name: &str) -> Option<u8> {
    SETS.iter()
        .find(|s| s.1.eq_ignore_ascii_case(name))
        .map(|s| s.0)
}

pub fn set_name(id: u8) -> Option<&'static str> {
    SETS.iter().find(|s| s.0 == id).map(|s| s.1)
}

/// Pièces pour activer un set (2 si inconnu).
pub fn set_pieces(id: u8) -> usize {
    SETS.iter().find(|s| s.0 == id).map_or(2, |s| s.2)
}

/// Pièces par set. Les runes Intangible ne comptent pas pour elles-mêmes : s'il y en a, une seule
/// compte comme une pièce de `joker`.
fn set_counts(runes: &[&Rune], joker: Option<u8>) -> [usize; 256] {
    let mut counts = [0usize; 256];
    for r in runes {
        counts[r.set_id as usize] += 1;
    }
    let has_joker = std::mem::take(&mut counts[INTANGIBLE as usize]) > 0;
    if let (true, Some(j)) = (has_joker, joker) {
        counts[j as usize] += 1;
    }
    counts
}

/// Les sets activés, un id par activation (deux paires d'Energy → `[1, 1]`), triés par id.
/// `joker` : le set que complète la rune Intangible (`intangible_set`), s'il y en a une.
pub fn active_sets(runes: &[&Rune], joker: Option<u8>) -> Vec<u8> {
    let counts = set_counts(runes, joker);
    let mut out = Vec::new();
    for (id, &n) in counts.iter().enumerate().filter(|(_, n)| **n > 0) {
        out.extend(std::iter::repeat_n(id as u8, n / set_pieces(id as u8)));
    }
    out
}

/// Le set que complète la rune Intangible d'un build, comme en jeu : le seul set cassé (des
/// pièces en trop, Intangible à part). Avec deux sets cassés ou plus, l'Intangible ne compte pour
/// aucun : `None`, comme sans rune Intangible.
pub fn intangible_set(runes: &[&Rune]) -> Option<u8> {
    if !runes.iter().any(|r| r.set_id == INTANGIBLE) {
        return None;
    }
    let counts = set_counts(runes, None);
    let mut broken = (0..=u8::MAX).filter(|&s| !counts[s as usize].is_multiple_of(set_pieces(s)));
    match (broken.next(), broken.next()) {
        (Some(s), None) => Some(s),
        _ => None,
    }
}

/// Stats de fiche d'un build, Intangible compris (`intangible_set`).
pub fn sheet_with_intangible(m: &Monster, runes: &[&Rune]) -> Stats {
    sheet_stats(m, runes, intangible_set(runes))
}

/// Apport des mains d'un équipement à la fiche : artefacts en valeur fixe, relique en % de la
/// base.
pub fn gear_points(m: &Monster, loadout: &Loadout) -> Stats {
    let mut out = [0.0; 8];
    let mains = loadout
        .artifacts
        .iter()
        .flatten()
        .filter_map(|a| a.main)
        .chain(loadout.relic.and_then(|r| r.main));
    for (stat, value) in mains {
        let (i, v) = effect_points(m, stat, value);
        out[i] += v;
    }
    out
}

/// Stats de fiche d'un build avec son équipement : `sheet_with_intangible` plus les mains des
/// artefacts et de la relique.
pub fn sheet_with_gear(m: &Monster, runes: &[&Rune], loadout: &Loadout) -> Stats {
    let mut out = sheet_with_intangible(m, runes);
    for (o, p) in out.iter_mut().zip(gear_points(m, loadout)) {
        *o += p;
    }
    out
}

/// Bonus de fiche des sets activés (sortie de `active_sets`).
/// Id du set Fight (+8 % d'ATK de base à toute l'équipe).
pub const FIGHT: u8 = 19;
/// Id du set Determination (+8 % de DEF de base à toute l'équipe).
pub const DETERMINATION: u8 = 20;
/// Id du set Enhance (+8 % de PV de base à toute l'équipe).
pub const ENHANCE: u8 = 21;

pub fn set_bonus(m: &Monster, active: &[u8]) -> Stats {
    let mut out = [0.0; 8];
    for id in active {
        match id {
            1 => out[Sheet::Hp] += m.base[Sheet::Hp] * 0.15,
            2 => out[Sheet::Def] += m.base[Sheet::Def] * 0.15,
            3 => out[Sheet::Spd] += m.base[Sheet::Spd] * 0.25,
            4 => out[Sheet::Cr] += 12.0,
            5 => out[Sheet::Cd] += 40.0,
            6 => out[Sheet::Acc] += 20.0,
            7 => out[Sheet::Res] += 20.0,
            8 => out[Sheet::Atk] += m.base[Sheet::Atk] * 0.35,
            _ => {}
        }
    }
    out
}

/// Stats de fiche : base + runes projetées + bonus de set, l'Intangible comptant pour
/// `joker`. `sheet_stats(m, &[], None)` donne la base.
pub fn sheet_stats(m: &Monster, runes: &[&Rune], joker: Option<u8>) -> Stats {
    let mut out = m.base;
    let parts = runes
        .iter()
        .map(|r| rune_stats(m, r))
        .chain(std::iter::once(set_bonus(m, &active_sets(runes, joker))));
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
            let points = if i <= Sheet::Def as usize {
                delta[i] / m.base[i] * 100.0
            } else {
                delta[i]
            };
            weights[i] * points / ROLL[i]
        })
        .sum()
}

/// Score d'une fiche : `score_gain` de (fiche − base).
pub fn score(m: &Monster, sheet: &Stats, weights: &Stats) -> f64 {
    let delta: Stats = std::array::from_fn(|i| sheet[i] - m.base[i]);
    score_gain(m, &delta, weights)
}

/// Rolls pondérés des subs ÷ maximum par rune (poids le plus fort × 5 + les trois suivants,
/// hors stat de la main stat). 0 si aucun poids.
pub fn efficiency(m: &Monster, runes: &[&Rune], weights: &Stats) -> f64 {
    let (mut got, mut max) = (0.0, 0.0);
    for r in runes {
        let mut subs = [0.0; 8];
        for s in &r.subs {
            let (i, v) = effect_points(m, s.stat, s.value);
            subs[i] += v;
        }
        got += score_gain(m, &subs, weights);
        let main = effect_points(m, r.main.stat, 0.0).0;
        let mut w: Vec<f64> = Sheet::ALL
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

/// Vitesse de combat d'une fiche : `ceil(SPD de fiche + base × bonus / 100)`, où `bonus_pct` est
/// le bonus du compte plus le lead.
pub fn combat_speed(m: &Monster, sheet: &Stats, bonus_pct: f64) -> f64 {
    ceil_speed(sheet[Sheet::Spd] + m.base[Sheet::Spd] * bonus_pct / 100.0)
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
