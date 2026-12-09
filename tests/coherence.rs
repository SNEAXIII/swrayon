use swrayon::coherence::{self, Archetype, RuneVerdict, Verdict};
use swrayon::export::{Account, Effect, Rune, Stat, Sub};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

fn sub(stat: Stat, value: f64) -> Sub {
    Sub {
        stat,
        value,
        gem: false,
        grind: 0.0,
    }
}

/// Rune Violent +15 de l'inventaire.
fn rune(id: u64, slot: u8, main: Stat, subs: Vec<Sub>) -> Rune {
    Rune {
        id,
        slot,
        set_id: 13,
        stars: 6,
        upgrade: 15,
        main: Effect {
            stat: main,
            value: 0.0,
        },
        innate: None,
        subs,
        owner: None,
        ancient: false,
        locked: false,
        rarity: 5,
    }
}

/// CR, CD, ATK% et SPD à 2 rolls chacun : une rune de nuker parfaite.
fn nuker(id: u64) -> Rune {
    rune(
        id,
        6,
        Stat::AtkPct,
        vec![
            sub(Stat::Cr, 12.0),
            sub(Stat::Cd, 14.0),
            sub(Stat::Spd, 12.0),
            sub(Stat::Hp, 0.0),
        ],
    )
}

fn judge_at(runes: Vec<Rune>, sell: f64) -> Vec<RuneVerdict> {
    coherence::evaluate(
        &Account {
            monsters: vec![],
            runes,
        },
        sell,
        0,
    )
}

fn judge(runes: Vec<Rune>) -> Vec<RuneVerdict> {
    judge_at(runes, 0.5)
}

fn one(r: Rune) -> RuneVerdict {
    judge(vec![r]).remove(0)
}

#[test]
fn nuker_rune_is_fully_coherent() {
    let mut r = nuker(1);
    r.subs[3] = sub(Stat::Atk, 0.0);
    r.subs.push(sub(Stat::AtkPct, 16.0));
    r.subs.remove(3);
    let v = one(r);
    // Nuker PvE avant Nuker rapide à égalité.
    assert_eq!(v.archetype, Some(Archetype::NukerPve));
    close(v.value, 1.0);
    close(v.coherence, 1.0);
}

#[test]
fn flat_stat_counts_on_the_reference_monster() {
    // ATK +20 = 2 % de 1 000 = 0,25 roll de 8 %.
    close(coherence::rolls(Stat::Atk, 20.0), 0.25);
    close(coherence::rolls(Stat::Hp, 375.0), 0.3125);
    close(coherence::rolls(Stat::Spd, 6.0), 1.0);
}

#[test]
fn main_stat_excludes_archetypes() {
    // Slot 4 CD avec des subs de tank : une main CD fait des dégâts, ni tank ni bruiser ; le
    // scaleur PV reprend le PV% (à égalité avec le scaleur DEF, le premier de la liste).
    let r = rune(
        1,
        4,
        Stat::Cd,
        vec![
            sub(Stat::HpPct, 16.0),
            sub(Stat::DefPct, 16.0),
            sub(Stat::Res, 16.0),
            sub(Stat::Acc, 8.0),
        ],
    );
    assert_eq!(one(r).archetype, Some(Archetype::HpScaler));
}

#[test]
fn damage_main_is_never_a_bruiser() {
    // Le cas réel : Violent slot 4 CD, ATK% 29, PV% 22, DEF% 14, SPD 10. PV% + DEF% battaient
    // l'ATK% pour le bruiser ; la main CD en fait un nuker.
    let r = rune(
        1,
        4,
        Stat::Cd,
        vec![
            sub(Stat::AtkPct, 29.0),
            sub(Stat::HpPct, 22.0),
            sub(Stat::DefPct, 14.0),
            sub(Stat::Spd, 10.0),
        ],
    );
    assert_eq!(one(r).archetype, Some(Archetype::NukerPve));
}

#[test]
fn speed_counts_against_a_slow_archetype() {
    let slow = |third: Sub| {
        rune(
            1,
            2,
            Stat::DefPct,
            vec![
                sub(Stat::HpPct, 16.0),
                sub(Stat::Def, 80.0),
                third,
                sub(Stat::Hp, 750.0),
            ],
        )
    };
    assert_eq!(
        one(slow(sub(Stat::Res, 16.0))).archetype,
        Some(Archetype::SlowTank)
    );
    // La même avec SPD : le tank lent la perd (bruiser et tank rapide à égalité).
    assert_eq!(
        one(slow(sub(Stat::Spd, 12.0))).archetype,
        Some(Archetype::Bruiser)
    );
}

#[test]
fn no_gem_below_one_roll() {
    // Toutes les subs servent déjà : la meilleure gemme (ATK +28) rapporte moins qu'elle coûte.
    let mut r = nuker(1);
    r.subs[3] = sub(Stat::AtkPct, 16.0);
    assert_eq!(one(r).gem, None);
}

#[test]
fn gem_replaces_the_off_archetype_sub() {
    let r = rune(
        1,
        6,
        Stat::AtkPct,
        vec![
            sub(Stat::Cr, 12.0),
            sub(Stat::Cd, 14.0),
            sub(Stat::Res, 16.0),
            sub(Stat::Atk, 20.0),
        ],
    );
    let v = one(r);
    let gem = v.gem.expect("a gem");
    // RES hors archétype → SPD au minimum légendaire, 7 = 1,17 roll.
    assert_eq!((gem.sub, gem.stat), (Stat::Res, Stat::Spd));
    close(gem.value, 7.0);
    close(gem.gain, 7.0 / 6.0);
    assert_eq!(v.verdict, Verdict::Gem);
}

#[test]
fn gemmed_rune_only_regems_its_gemmed_sub() {
    let mut r = rune(
        1,
        6,
        Stat::AtkPct,
        vec![
            sub(Stat::Cr, 12.0),
            sub(Stat::Cd, 14.0),
            sub(Stat::Res, 16.0),
            sub(Stat::Atk, 20.0),
        ],
    );
    // CR gemmé : seule cette sub peut changer, et la remplacer fait perdre.
    r.subs[0].gem = true;
    assert_eq!(one(r).gem, None);
}

#[test]
fn grind_counts_only_above_the_current_grind() {
    let mut atk = sub(Stat::AtkPct, 12.0);
    atk.grind = 4.0;
    let r = rune(
        1,
        6,
        Stat::AtkPct,
        vec![
            sub(Stat::Cr, 12.0),
            sub(Stat::Cd, 14.0),
            sub(Stat::Spd, 12.0),
            atk,
        ],
    );
    let grinds = one(r).grinds;
    // ATK% : 5 − 4 = 1 % = 0,125 roll, sous le demi-roll ; SPD : 4 = 0,67 roll.
    assert_eq!(grinds.len(), 1, "{grinds:?}");
    assert_eq!(grinds[0].stat, Stat::Spd);
    close(grinds[0].value, 4.0);
}

#[test]
fn ancient_potential_is_higher() {
    let base = rune(
        1,
        6,
        Stat::AtkPct,
        vec![
            sub(Stat::Cr, 12.0),
            sub(Stat::Cd, 14.0),
            sub(Stat::Res, 16.0),
            sub(Stat::AtkPct, 16.0),
        ],
    );
    let mut ancient = base.clone();
    ancient.ancient = true;
    let (normal, old) = (one(base), one(ancient));
    assert!(old.potential > normal.potential, "{old:?} {normal:?}");
    assert!(old.gem.unwrap().ancient);
}

/// Une rune slot 1 aux subs minuscules : même gemmée et meulée au max, sous la moitié d'une
/// rune parfaite.
fn weak(id: u64) -> Rune {
    rune(
        id,
        1,
        Stat::Atk,
        vec![
            sub(Stat::Res, 1.0),
            sub(Stat::Acc, 1.0),
            sub(Stat::Cr, 1.0),
            sub(Stat::Cd, 1.0),
        ],
    )
}

#[test]
fn verdicts() {
    let mut filler = weak(1);
    filler.set_id = 1;
    let mut locked = weak(2);
    locked.locked = true;
    let mut worn = weak(3);
    worn.owner = Some(42);
    let mut promising = nuker(5);
    promising.upgrade = 6;
    let out = judge(vec![filler, locked, worn, promising, weak(6)]);
    let verdicts: Vec<Verdict> = out.iter().map(|v| v.verdict).collect();
    assert_eq!(
        verdicts,
        [
            Verdict::Undecided,
            Verdict::Keep,
            Verdict::Replace,
            Verdict::Upgrade,
            Verdict::Sell,
        ]
    );
}

#[test]
fn rank_within_the_slot() {
    let mut best = nuker(2);
    best.slot = 1;
    best.main.stat = Stat::Atk;
    let out = judge(vec![weak(1), best, nuker(3)]);
    // Slot 1 : la nuker vaut plus que la faible ; seule au slot 6, l'autre est 1 aussi.
    close(out[1].rank, 1.0);
    close(out[0].rank, 0.5);
    close(out[2].rank, 1.0);
}

#[test]
fn potential_below_12_counts_gem_grinds_and_left_rolls() {
    let mut r = weak(1);
    r.upgrade = 9;
    // Nuker PvE : CR 1 + CD 1 = 0,31 roll ; gemme ATK% 13 meulée à 10 = 23 % = 2,875 rolls
    // (mieux que SPD 10 + 5 = 2,5) ; un palier restant (+12) = 1 roll.
    let expected = (1.0 / 6.0 + 1.0 / 7.0 + 23.0 / 8.0 + 1.0) / 8.0;
    let v = judge_at(vec![r.clone()], 0.5).remove(0);
    close(v.potential, expected);
    assert_eq!(v.verdict, Verdict::Upgrade);
    assert_eq!(judge_at(vec![r], 0.6).remove(0).verdict, Verdict::Sell);
}

#[test]
fn value_in_every_archetype_and_set_content() {
    let v = one(nuker(1));
    // Slot 6 ATK% : un tank est exclu, un nuker lent garde CR et CD mais perd la SPD.
    assert_eq!(v.value_in(Archetype::FastTank), None);
    let slow = v.value_in(Archetype::SlowNuker).unwrap();
    assert!(slow < v.value, "{slow} {}", v.value);
    use coherence::Content;
    // Will sert PvE et PvP ; Energy est du remplissage ; Intangible va partout.
    assert!(Content::Pve.has(15) && Content::Pvp.has(15));
    assert!(Content::Filler.has(1) && !Content::Pve.has(1));
    assert!(Content::Filler.has(25));
}

#[test]
fn fastest_runes_of_a_slot_are_never_sold() {
    // Faible partout, sauf une SPD 24 : vendue sans protection, gardée parmi les 1 plus rapides.
    let mut fast = weak(1);
    fast.subs[0] = sub(Stat::Spd, 24.0);
    let mut slow = weak(2);
    slow.subs[0] = sub(Stat::Spd, 6.0);
    let account = Account {
        monsters: vec![],
        runes: vec![fast, slow],
    };
    let none = coherence::evaluate(&account, 1.5, 0);
    assert_eq!(none[0].verdict, Verdict::Sell);
    let one = coherence::evaluate(&account, 1.5, 1);
    assert!(one[0].fast && !one[1].fast);
    assert_ne!(one[0].verdict, Verdict::Sell);
    assert_eq!(one[1].verdict, Verdict::Sell);
    assert_eq!(coherence::sub_speed(&account.runes[0]), 24.0);
}
