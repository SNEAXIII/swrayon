use swrayon::export::{self, Effect, Stat};

fn mini() -> export::Account {
    export::load("tests/fixtures/mini_export.json").unwrap()
}

#[test]
fn base_stats() {
    let account = mini();
    assert_eq!(account.monsters.len(), 2);
    let m = &account.monsters[0];
    assert_eq!(
        (m.unit_id, m.master_id, m.level, m.stars, m.element),
        (1001, 14105, 40, 6, 2)
    );
    assert_eq!(m.base, [9000.0, 800.0, 500.0, 103.0, 15.0, 50.0, 15.0, 0.0]);
}

#[test]
fn skill_levels() {
    let account = mini();
    assert_eq!(
        account.monsters[0].skills,
        [(5505, 2), (5510, 3), (5515, 4)]
    );
    // Champ absent : aucun skill.
    assert!(account.monsters[1].skills.is_empty());
}

#[test]
fn runes_owner_and_subs() {
    let account = mini();
    assert_eq!(account.runes.len(), 9);
    let owned = account
        .runes
        .iter()
        .filter(|r| r.owner == Some(1001))
        .count();
    assert_eq!(owned, 6);
    assert_eq!(
        account.runes.iter().filter(|r| r.owner.is_none()).count(),
        3
    );

    let r = account.runes.iter().find(|r| r.id == 901).unwrap();
    assert_eq!((r.slot, r.set_id, r.stars, r.upgrade), (1, 13, 6, 15));
    assert_eq!(
        r.main,
        Effect {
            stat: Stat::Atk,
            value: 160.0
        }
    );
    assert_eq!(
        r.innate,
        Some(Effect {
            stat: Stat::Res,
            value: 8.0
        })
    );
    // [8, 15, 0, 4] : SPD 15 meulé de 4.
    assert_eq!(
        (
            r.subs[0].stat,
            r.subs[0].value,
            r.subs[0].gem,
            r.subs[0].grind
        ),
        (Stat::Spd, 19.0, false, 4.0)
    );
    assert!(r.subs[2].gem);

    let free = account.runes.iter().find(|r| r.id == 802).unwrap();
    assert_eq!((free.upgrade, free.innate), (9, None));
    // Rune ancienne : class 15.
    assert_eq!(account.runes.iter().find(|r| r.id == 803).unwrap().stars, 5);
}

#[test]
fn value_text_marks_percent_stats() {
    assert_eq!(Stat::Spd.value_text(42.0), "SPD +42");
    assert_eq!(Stat::AtkPct.value_text(14.0), "ATK +14 %");
    assert_eq!(Stat::Cr.value_text(12.0), "CR +12 %");
    assert_eq!(Stat::Hp.value_text(210.0), "HP +210");
}

#[test]
fn missing_file_is_an_error() {
    assert!(export::load("tests/fixtures/absent.json").is_err());
}

#[test]
#[ignore]
fn real_export() {
    let Ok(path) = swrayon::default_export() else {
        eprintln!("no export in data/, test skipped");
        return;
    };
    let account = export::load(&path).unwrap();
    assert!(!account.monsters.is_empty() && !account.runes.is_empty());
    assert!(account.monsters.iter().any(|m| !m.skills.is_empty()));
}

#[test]
fn ancient_and_locked_runes() {
    let account = mini();
    let rune = |id| account.runes.iter().find(|r| r.id == id).unwrap();
    // `class` 15 : une antique 5★.
    assert!(rune(803).ancient);
    assert_eq!(rune(803).stars, 5);
    assert!(!rune(801).ancient);
    assert!(rune(802).locked);
    assert!(!rune(801).locked);
    assert_eq!(rune(801).rarity, 5);
}
