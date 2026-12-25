//! Cohérence de runes (`docs/coherence-runes.md`) : l'archétype que sert chaque rune, la part de
//! ses rolls qui le servent, la gemme et les meules qui la rapprochent de lui, et un verdict.

use crate::export::{Account, Rune, Stat};
use crate::stats::{ROLL, Sheet};

/// Le rôle qu'une rune peut servir, sans monstre (celui d'un monstre est son phénotype).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Archetype {
    NukerPve,
    FastNuker,
    SlowNuker,
    HpScaler,
    DefScaler,
    Bruiser,
    FastTank,
    SlowTank,
    Control,
    Support,
}

impl Archetype {
    // ponytail: à égalité de valeur et de cohérence, le premier de la liste l'emporte ; Nuker PvE
    // couvre Nuker rapide (mêmes stats plus l'ATK fixe), qui ne sort donc qu'à égalité.
    pub const ALL: [Archetype; 10] = {
        use Archetype::*;
        [
            NukerPve, FastNuker, SlowNuker, HpScaler, DefScaler, Bruiser, FastTank, SlowTank,
            Control, Support,
        ]
    };

    pub fn name(self) -> &'static str {
        use Archetype::*;
        match self {
            NukerPve => "Nuker PvE",
            FastNuker => "Fast nuker",
            SlowNuker => "Slow nuker",
            HpScaler => "HP scaler",
            DefScaler => "DEF scaler",
            Bruiser => "Bruiser",
            FastTank => "Fast tank",
            SlowTank => "Slow tank",
            Control => "Control",
            Support => "Support",
        }
    }

    /// Les stats qui servent l'archétype. SPD n'y est jamais pour un archétype lent.
    pub fn stats(self) -> &'static [Stat] {
        use Archetype::*;
        use Stat::*;
        match self {
            NukerPve => &[AtkPct, Cr, Cd, Spd, Atk],
            FastNuker => &[Spd, AtkPct, Cr, Cd],
            SlowNuker => &[AtkPct, Cr, Cd, Atk],
            HpScaler => &[HpPct, Cr, Cd, Spd, Hp],
            DefScaler => &[DefPct, Cr, Cd, Spd, Def],
            Bruiser => &[HpPct, DefPct, Cr, Cd, Spd],
            FastTank => &[Spd, HpPct, DefPct, Res],
            SlowTank => &[HpPct, DefPct, Res, Hp, Def],
            Control => &[Spd, Acc, HpPct, DefPct],
            Support => &[Spd, HpPct, DefPct, Res],
        }
    }

    /// Compo lente (Leo) : la SPD compte contre la rune.
    pub fn slow(self) -> bool {
        matches!(self, Archetype::SlowNuker | Archetype::SlowTank)
    }

    /// Apport d'un effet à l'archétype, en rolls : positif s'il le sert, négatif pour la SPD d'un
    /// archétype lent, 0 sinon.
    fn contribution(self, stat: Stat, value: f64) -> f64 {
        if self.slow() && stat == Stat::Spd {
            -rolls(stat, value)
        } else if self.stats().contains(&stat) {
            rolls(stat, value)
        } else {
            0.0
        }
    }

    /// Les mains des slots 2/4/6 qui désignent l'archétype : la main décide de la famille, les subs
    /// départagent dedans. CR/CD = dégâts (nukers et scaleurs) ; le bruiser, les tanks, le
    /// contrôle et le support prennent des mains PV%, DEF%, SPD, RES ou ACC.
    pub fn mains(self) -> &'static [Stat] {
        use Archetype::*;
        use Stat::*;
        match self {
            NukerPve => &[AtkPct, Cr, Cd, Spd, Atk],
            FastNuker => &[Spd, AtkPct, Cr, Cd],
            SlowNuker => &[AtkPct, Cr, Cd, Atk],
            HpScaler => &[HpPct, Cr, Cd, Spd, Hp],
            DefScaler => &[DefPct, Cr, Cd, Spd, Def],
            Bruiser => &[HpPct, DefPct, Spd],
            FastTank => &[Spd, HpPct, DefPct, Res],
            SlowTank => &[HpPct, DefPct, Res, Hp, Def],
            Control => &[Spd, Acc, HpPct, DefPct],
            Support => &[Spd, HpPct, DefPct, Res],
        }
    }

    /// La main des slots 2/4/6 doit désigner l'archétype ; celle des slots 1/3/5 est imposée.
    fn accepts(self, rune: &Rune) -> bool {
        !matches!(rune.slot, 2 | 4 | 6) || self.mains().contains(&rune.main.stat)
    }
}

/// Rolls d'une rune parfaite : 4 subs et 4 montées.
const PERFECT: f64 = 8.0;

/// Monstre de référence pour les stats fixes : PV, ATK, DEF de base.
const REFERENCE: [f64; 3] = [15_000.0, 1_000.0, 800.0];

/// Un effet en rolls de sub légendaire 6★ ; une stat fixe passe d'abord en % du monstre de
/// référence.
pub fn rolls(stat: Stat, value: f64) -> f64 {
    use Stat::*;
    let (sheet, pct) = match stat {
        Hp => (Sheet::Hp, value / REFERENCE[0] * 100.0),
        Atk => (Sheet::Atk, value / REFERENCE[1] * 100.0),
        Def => (Sheet::Def, value / REFERENCE[2] * 100.0),
        HpPct => (Sheet::Hp, value),
        AtkPct => (Sheet::Atk, value),
        DefPct => (Sheet::Def, value),
        Spd => (Sheet::Spd, value),
        Cr => (Sheet::Cr, value),
        Cd => (Sheet::Cd, value),
        Res => (Sheet::Res, value),
        Acc => (Sheet::Acc, value),
    };
    pct / ROLL[sheet]
}

/// Une fourchette légendaire et le maximum antique (le minimum antique est le légendaire).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub ancient_max: f64,
}

const fn range(min: f64, max: f64, ancient_max: f64) -> Range {
    Range {
        min,
        max,
        ancient_max,
    }
}

impl Range {
    fn max(self, ancient: bool) -> f64 {
        if ancient { self.ancient_max } else { self.max }
    }
}

/// Gemme légendaire.
pub fn gem_range(stat: Stat) -> Range {
    use Stat::*;
    match stat {
        Hp => range(400.0, 580.0, 640.0),
        HpPct | AtkPct | DefPct => range(9.0, 13.0, 15.0),
        Atk | Def => range(28.0, 40.0, 44.0),
        Spd => range(7.0, 10.0, 11.0),
        Cr => range(6.0, 9.0, 10.0),
        Cd => range(7.0, 10.0, 12.0),
        Res | Acc => range(8.0, 11.0, 13.0),
    }
}

/// Meule légendaire : PV, ATK, DEF (fixes et %) et SPD seulement.
pub fn grind_range(stat: Stat) -> Option<Range> {
    use Stat::*;
    Some(match stat {
        Hp => range(430.0, 550.0, 610.0),
        HpPct | AtkPct | DefPct => range(5.0, 10.0, 12.0),
        Atk | Def => range(18.0, 30.0, 34.0),
        Spd => range(4.0, 5.0, 6.0),
        _ => return None,
    })
}

/// Une ligne de rune : innée (`sub == None`) ou sub, valeur sans meule et meule à part.
#[derive(Debug, Clone, Copy)]
struct Line {
    stat: Stat,
    base: f64,
    grind: f64,
    sub: Option<usize>,
}

fn lines(rune: &Rune) -> Vec<Line> {
    rune.innate
        .map(|e| Line {
            stat: e.stat,
            base: e.value,
            grind: 0.0,
            sub: None,
        })
        .into_iter()
        .chain(rune.subs.iter().enumerate().map(|(i, s)| Line {
            stat: s.stat,
            base: s.value - s.grind,
            grind: s.grind,
            sub: Some(i),
        }))
        .collect()
}

/// (rolls utiles, rolls au total) de `lines` pour `a`.
fn fit(a: Archetype, lines: &[Line]) -> (f64, f64) {
    lines.iter().fold((0.0, 0.0), |(useful, total), l| {
        let v = l.base + l.grind;
        (useful + a.contribution(l.stat, v), total + rolls(l.stat, v))
    })
}

/// La gemme proposée : remplacer la sub `sub` par `stat`, à la valeur `value`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GemTip {
    pub sub: Stat,
    pub stat: Stat,
    pub value: f64,
    /// Gain en rolls utiles.
    pub gain: f64,
    pub ancient: bool,
}

impl GemTip {
    /// « RES → SPD +7 », préfixé de « A » pour une gemme antique.
    pub fn text(&self) -> String {
        format!(
            "{}{} → {}",
            if self.ancient { "A " } else { "" },
            self.sub.name(),
            self.stat.value_text(self.value)
        )
    }
}

/// Une meule proposée : `value` sur la sub `stat`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrindTip {
    pub stat: Stat,
    pub value: f64,
    /// Gain en rolls utiles, au-dessus de la meule en place.
    pub gain: f64,
    pub ancient: bool,
}

impl GrindTip {
    /// « SPD +4 », préfixé de « A » pour une meule antique.
    pub fn text(&self) -> String {
        format!(
            "{}{}",
            if self.ancient { "A " } else { "" },
            self.stat.value_text(self.value)
        )
    }
}

/// Les meules d'une rune : « SPD +4, ATK +5 % ».
pub fn grinds_text(grinds: &[GrindTip]) -> String {
    grinds
        .iter()
        .map(GrindTip::text)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Les gemmes possibles pour `a` : (index de la ligne remplacée, nouvelle stat). Seulement la sub
/// déjà gemmée s'il y en a une ; jamais une stat déjà sur la rune.
fn gem_options<'a>(
    a: Archetype,
    rune: &'a Rune,
    lines: &'a [Line],
) -> impl Iterator<Item = (usize, Stat)> + 'a {
    let gemmed = rune.subs.iter().position(|s| s.gem);
    let present = move |stat: Stat| rune.main.stat == stat || lines.iter().any(|l| l.stat == stat);
    lines
        .iter()
        .enumerate()
        .filter(move |(_, l)| l.sub.is_some() && gemmed.is_none_or(|g| l.sub == Some(g)))
        .flat_map(move |(i, _)| {
            a.stats()
                .iter()
                .filter(move |&&s| !present(s))
                .map(move |&s| (i, s))
        })
}

/// La meilleure gemme pour `a`, chaque stat gemmée valant `value(stat)` ; `None` sans gain.
fn best_gem(
    a: Archetype,
    rune: &Rune,
    lines: &[Line],
    value: impl Fn(Stat) -> f64,
) -> Option<(usize, GemTip)> {
    gem_options(a, rune, lines)
        .map(|(i, stat)| {
            let l = &lines[i];
            let v = value(stat);
            // La sub remplacée perd tout : montées et meule.
            let gain = a.contribution(stat, v) - a.contribution(l.stat, l.base + l.grind);
            let tip = GemTip {
                sub: l.stat,
                stat,
                value: v,
                gain,
                ancient: rune.ancient,
            };
            (i, tip)
        })
        .filter(|(_, t)| t.gain > 1e-9)
        .max_by(|x, y| x.1.gain.total_cmp(&y.1.gain))
}

/// Les meules qui servent `a`, chaque meule valant `value(stat)` ; une meule ne compte que ce
/// qu'elle ajoute au-dessus de celle en place.
fn grinds(
    a: Archetype,
    rune: &Rune,
    lines: &[Line],
    value: impl Fn(Range) -> f64,
) -> Vec<GrindTip> {
    let mut out: Vec<GrindTip> = lines
        .iter()
        .filter(|l| l.sub.is_some() && a.contribution(l.stat, 1.0) > 0.0)
        .filter_map(|l| {
            let v = value(grind_range(l.stat)?);
            let gain = rolls(l.stat, v - l.grind);
            Some(GrindTip {
                stat: l.stat,
                value: v,
                gain,
                ancient: rune.ancient,
            })
        })
        .filter(|g| g.gain > 1e-9)
        .collect();
    out.sort_by(|x, y| y.gain.total_cmp(&x.gain));
    out
}

/// La valeur de `a` avec la meilleure gemme au max et toutes les meules utiles au max : chaque
/// gemme possible est essayée meules comprises (une gemme ATK% meulée bat une gemme SPD meulée).
fn potential(a: Archetype, rune: &Rune) -> f64 {
    let base = lines(rune);
    let maxed = |mut lines: Vec<Line>| {
        for l in lines.iter_mut().filter(|l| l.sub.is_some()) {
            if let Some(r) = grind_range(l.stat).filter(|_| a.contribution(l.stat, 1.0) > 0.0) {
                l.grind = l.grind.max(r.max(rune.ancient));
            }
        }
        fit(a, &lines).0 / PERFECT
    };
    gem_options(a, rune, &base)
        .map(|(i, stat)| {
            let mut lines = base.clone();
            lines[i] = Line {
                stat,
                base: gem_range(stat).max(rune.ancient),
                grind: 0.0,
                sub: lines[i].sub,
            };
            maxed(lines)
        })
        .fold(maxed(base.clone()), f64::max)
}

/// Le roll moyen d'une sub 6★ : le milieu de sa fourchette.
fn roll_mean(stat: Stat) -> f64 {
    use Stat::*;
    match stat {
        HpPct | AtkPct | DefPct => 6.5,
        Spd | Cr => 5.0,
        Cd => 5.5,
        Res | Acc => 6.0,
        Hp => 255.0,
        Atk | Def => 15.0,
    }
}

/// Rolls utiles que la rune gagnera en moyenne pour `a` d'ici +12 : un palier monte une sub au
/// hasard, ou en ajoute une, de stat tirée parmi celles absentes, tant qu'il y en a moins de 4 ;
/// chaque montée vaut un roll moyen. Sous +12, la pire sub qui ne sert pas `a` (jamais la SPD) est supposée
/// gemmée à +12 (valeur basse légendaire) : elle perd sa valeur et ses montées, la gemme
/// supposée revient avec le gain. `None` sous 3 subs et sous +9 : trop tôt pour juger.
// ponytail: seules les subs connues peuvent être gemmées ; une 4e sub à venir, même hors
// archétype, compte à sa moyenne.
fn expected_gain(a: Archetype, rune: &Rune, lines: &[Line]) -> Option<(f64, Option<GemTip>)> {
    if rune.subs.len() < 3 && rune.upgrade < 9 {
        return None;
    }
    let left = [3, 6, 9, 12].iter().filter(|&&p| p > rune.upgrade).count();
    let roll = |stat: Stat| a.contribution(stat, roll_mean(stat));
    let present = |stat: Stat| {
        rune.main.stat == stat
            || rune.innate.is_some_and(|i| i.stat == stat)
            || rune.subs.iter().any(|s| s.stat == stat)
    };
    let absent: Vec<f64> = Stat::ALL
        .into_iter()
        .filter(|&s| !present(s))
        .map(roll)
        .collect();
    let new_sub = absent.iter().sum::<f64>() / absent.len().max(1) as f64;
    // L'apport d'un roll sur chaque sub ; une sub ajoutée, de stat inconnue, vaut la moyenne.
    let mut subs: Vec<f64> = rune.subs.iter().map(|s| roll(s.stat)).collect();
    // Apport espéré des montées sur chaque sub connue.
    let mut into = vec![0.0; rune.subs.len()];
    let mut gain = 0.0;
    for _ in 0..left {
        if subs.len() < 4 {
            gain += new_sub;
            subs.push(new_sub);
        } else {
            let n = subs.len() as f64;
            gain += subs.iter().sum::<f64>() / n;
            for (acc, r) in into.iter_mut().zip(&subs) {
                *acc += r / n;
            }
        }
    }
    if rune.upgrade >= GEM_LEVEL {
        return Some((gain, None));
    }
    // La gemme : sur une sub qui ne sert pas `a`, la stat qui lui rapporte le plus.
    let gem = gem_options(a, rune, lines)
        .filter_map(|(i, stat)| {
            let l = &lines[i];
            let k = l.sub?;
            // Une sub SPD n'est jamais gemmée, même pour un archétype lent.
            if roll(l.stat) > 0.0 || l.stat == Stat::Spd {
                return None;
            }
            let value = gem_range(stat).min;
            let lost = a.contribution(l.stat, l.base + l.grind) + into[k];
            Some(GemTip {
                sub: l.stat,
                stat,
                value,
                gain: a.contribution(stat, value) - lost,
                ancient: rune.ancient,
            })
        })
        .filter(|t| t.gain > 1e-9)
        .max_by(|x, y| x.gain.total_cmp(&y.gain));
    Some((gain + gem.map_or(0.0, |g| g.gain), gem))
}

/// Le verdict sur une rune, dans l'ordre d'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Verdict {
    Sell,
    /// Sous le seuil mais équipée : à retirer de son monstre avant de la vendre.
    Replace,
    Gem,
    Grind,
    Upgrade,
    /// Set de remplissage : l'utilisateur décide avec la valeur et le rang.
    Undecided,
    Keep,
}

impl Verdict {
    pub const ALL: [Verdict; 7] = {
        use Verdict::*;
        [Sell, Replace, Gem, Grind, Upgrade, Undecided, Keep]
    };

    pub fn name(self) -> &'static str {
        use Verdict::*;
        match self {
            Sell => "Sell",
            Replace => "Replace",
            Gem => "Gem",
            Grind => "Grind",
            Upgrade => "Upgrade",
            Undecided => "Undecided",
            Keep => "Keep",
        }
    }
}

/// Le jugement d'une rune.
#[derive(Debug, Clone, PartialEq)]
pub struct RuneVerdict {
    pub rune_id: u64,
    /// `None` : aucun archétype n'accepte sa main.
    pub archetype: Option<Archetype>,
    /// Part des rolls qui servent l'archétype (0 à 1).
    pub coherence: f64,
    /// Rolls utiles ÷ ceux d'une rune parfaite ; une antique peut dépasser 1.
    pub value: f64,
    /// La valeur après la meilleure gemme et les meules au max ; sous +12, en plus, chaque palier
    /// restant compte pour un roll utile.
    pub potential: f64,
    /// Part des runes du même slot de valeur inférieure ou égale (1 = la meilleure).
    pub rank: f64,
    pub verdict: Verdict,
    pub gem: Option<GemTip>,
    pub grinds: Vec<GrindTip>,
    /// La valeur dans chaque archétype, dans l'ordre d'`Archetype::ALL` ; `None` si sa main
    /// l'exclut. Pour trouver les runes qui peuvent servir un archétype sans que ce soit le leur.
    pub values: [Option<f64>; 10],
    /// Parmi les runes les plus rapides de son slot : jamais vendue.
    pub fast: bool,
    /// La valeur espérée dans chaque archétype, dans l'ordre d'`Archetype::ALL` : la valeur plus
    /// l'apport moyen des paliers restants jusqu'à +12 et la gemme supposée ; `None` si sa main
    /// l'exclut ou si la rune a moins de 3 subs sous +9.
    pub expected: [Option<f64>; 10],
    /// La gemme que la valeur espérée suppose, par archétype : à signaler, elle n'est pas posée.
    pub expected_gems: [Option<GemTip>; 10],
}

impl RuneVerdict {
    /// La valeur de la rune dans `a`, `None` si sa main l'exclut.
    pub fn value_in(&self, a: Archetype) -> Option<f64> {
        self.values[Archetype::ALL.iter().position(|&x| x == a)?]
    }

    /// La valeur espérée de la rune dans `a`, `None` si sa main l'exclut.
    pub fn expected_in(&self, a: Archetype) -> Option<f64> {
        self.expected[Archetype::ALL.iter().position(|&x| x == a)?]
    }

    /// La gemme que la valeur espérée dans `a` suppose.
    pub fn expected_gem_in(&self, a: Archetype) -> Option<GemTip> {
        self.expected_gems[Archetype::ALL.iter().position(|&x| x == a)?]
    }
}

/// Sets de remplissage : aucun verdict automatique.
const FILLER: [u8; 9] = [1, 2, 18, 19, 20, 21, 22, 23, 24];
const PVE: [u8; 4] = [4, 5, 8, 15];
const PVP: [u8; 10] = [3, 6, 7, 10, 11, 13, 14, 15, 16, 17];

/// Le contenu d'un set, selon l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    Pve,
    Pvp,
    Filler,
}

impl Content {
    pub const ALL: [Content; 3] = [Content::Pve, Content::Pvp, Content::Filler];

    pub fn name(self) -> &'static str {
        match self {
            Content::Pve => "PvE",
            Content::Pvp => "PvP",
            Content::Filler => "Filler",
        }
    }

    /// Le set `id` sert ce contenu (Will sert PvE et PvP ; Intangible complète tout set).
    pub fn has(self, id: u8) -> bool {
        id == crate::stats::INTANGIBLE
            || match self {
                Content::Pve => PVE.contains(&id),
                Content::Pvp => PVP.contains(&id),
                Content::Filler => FILLER.contains(&id),
            }
    }
}

/// Montée à partir de laquelle une rune prend une gemme.
const GEM_LEVEL: u8 = 12;

/// La SPD des subs et de l'innée, meule comprise (la main SPD d'un slot 2 ne départage rien).
pub fn sub_speed(rune: &Rune) -> f64 {
    let subs: f64 = rune
        .subs
        .iter()
        .filter(|s| s.stat == Stat::Spd)
        .map(|s| s.value)
        .sum();
    subs + rune
        .innate
        .filter(|i| i.stat == Stat::Spd)
        .map_or(0.0, |i| i.value)
}

/// Juge chaque rune ; `sell` : potentiel sous lequel une rune est à vendre (0,5 = la moitié d'une
/// rune parfaite) ; `fast` : les runes les plus rapides de chaque slot (`sub_speed`, ex aequo
/// compris), jamais vendues.
pub fn evaluate(account: &Account, sell: f64, fast: usize) -> Vec<RuneVerdict> {
    let mut out: Vec<RuneVerdict> = account.runes.iter().map(|r| judge(r, sell)).collect();
    // Rang dans le slot : part des runes de valeur ≤.
    let mut by_slot: [Vec<f64>; 7] = Default::default();
    for (v, r) in out.iter().zip(&account.runes) {
        by_slot[usize::from(r.slot.min(6))].push(v.value);
    }
    for values in &mut by_slot {
        values.sort_by(f64::total_cmp);
    }
    for (v, r) in out.iter_mut().zip(&account.runes) {
        let values = &by_slot[usize::from(r.slot.min(6))];
        let below = values.partition_point(|&x| x <= v.value);
        v.rank = below as f64 / values.len() as f64;
    }
    for slot in 1..=6 {
        let mut speeds: Vec<f64> = account
            .runes
            .iter()
            .filter(|r| r.slot == slot)
            .map(sub_speed)
            .filter(|&x| x > 0.0)
            .collect();
        speeds.sort_by(|a, b| b.total_cmp(a));
        let Some(&floor) = speeds.get(fast.min(speeds.len()).wrapping_sub(1)) else {
            continue;
        };
        for (v, r) in out.iter_mut().zip(&account.runes) {
            if r.slot == slot && sub_speed(r) >= floor && sub_speed(r) > 0.0 {
                v.fast = true;
                if matches!(v.verdict, Verdict::Sell | Verdict::Replace) {
                    let ready = r.upgrade >= GEM_LEVEL;
                    v.verdict = verdict(r, true, v.gem.as_ref(), &v.grinds, ready);
                }
            }
        }
    }
    out
}

fn judge(rune: &Rune, sell: f64) -> RuneVerdict {
    let lines = lines(rune);
    let fits = Archetype::ALL.map(|a| a.accepts(rune).then(|| fit(a, &lines)));
    let values = fits.map(|f| f.map(|(useful, _)| useful / PERFECT));
    let mut expected_gems = [None; 10];
    let expected = std::array::from_fn(|i| {
        let (gain, gem) = expected_gain(Archetype::ALL[i], rune, &lines)?;
        expected_gems[i] = gem;
        Some(values[i]? + gain / PERFECT)
    });
    let best = Archetype::ALL
        .into_iter()
        .zip(fits)
        .filter_map(|(a, f)| Some((a, f?)))
        .max_by(|(_, x), (_, y)| {
            // À égalité, le premier de la liste : `max_by` garde le dernier, d'où l'ordre inversé.
            x.0.total_cmp(&y.0)
                .then((x.0 / x.1).total_cmp(&(y.0 / y.1)))
                .then(std::cmp::Ordering::Greater)
        });
    let Some((a, (useful, total))) = best else {
        return RuneVerdict {
            rune_id: rune.id,
            archetype: None,
            coherence: 0.0,
            value: 0.0,
            potential: 0.0,
            rank: 0.0,
            verdict: verdict(rune, false, None, &[], false),
            gem: None,
            grinds: vec![],
            values,
            fast: false,
            expected,
            expected_gems,
        };
    };
    let value = useful / PERFECT;
    let coherence = if total > 0.0 {
        (useful / total).max(0.0)
    } else {
        0.0
    };
    let ready = rune.upgrade >= GEM_LEVEL;
    let (potential, gem, grinds) = if ready {
        let gem = best_gem(a, rune, &lines, |s| gem_range(s).min)
            .map(|g| g.1)
            .filter(|g| g.gain >= 1.0);
        let grinds: Vec<GrindTip> = grinds(a, rune, &lines, |r| r.min)
            .into_iter()
            .filter(|g| g.gain >= 0.5)
            .collect();
        (potential(a, rune), gem, grinds)
    } else {
        // Potentiel max : chaque palier restant donne un roll utile, puis gemme et meules au max.
        let left = [3, 6, 9, 12].iter().filter(|&&p| p > rune.upgrade).count();
        (potential(a, rune) + left as f64 / PERFECT, None, vec![])
    };
    let passes = potential >= sell;
    RuneVerdict {
        rune_id: rune.id,
        archetype: Some(a),
        coherence,
        value,
        potential,
        rank: 0.0,
        verdict: verdict(rune, passes, gem.as_ref(), &grinds, ready),
        gem,
        grinds,
        values,
        fast: false,
        expected,
        expected_gems,
    }
}

fn verdict(
    rune: &Rune,
    passes: bool,
    gem: Option<&GemTip>,
    grinds: &[GrindTip],
    ready: bool,
) -> Verdict {
    if FILLER.contains(&rune.set_id) {
        Verdict::Undecided
    } else if !passes {
        if rune.locked {
            Verdict::Keep
        } else if rune.owner.is_some() {
            Verdict::Replace
        } else {
            Verdict::Sell
        }
    } else if !ready {
        Verdict::Upgrade
    } else if gem.is_some() {
        Verdict::Gem
    } else if !grinds.is_empty() {
        Verdict::Grind
    } else {
        Verdict::Keep
    }
}
