use swrayon::export;
use swrayon::gear::{self, RelicFamily, RelicStat};

fn mini() -> export::Account {
    export::load("tests/fixtures/mini_export.json").unwrap()
}

#[test]
fn equipped_element_artifact() {
    let account = mini();
    assert_eq!(account.artifacts.len(), 4);
    let a = account.artifacts.iter().find(|a| a.id == 5001).unwrap();
    assert_eq!((a.slot, a.element, a.archetype), (1, 2, 0));
    assert_eq!((a.rank, a.level, a.owner), (5, 15, Some(1001)));
    assert!(!a.intangible);
    assert_eq!(a.main, Some((export::Stat::Hp, 1500.0)));
    assert_eq!(a.effects, [(209, 2.0), (224, 14.0)]);
}

#[test]
fn free_archetype_artifact() {
    let account = mini();
    let a = account.artifacts.iter().find(|a| a.id == 5002).unwrap();
    assert_eq!((a.slot, a.element, a.archetype, a.owner), (2, 0, 1, None));
    assert_eq!(a.main, Some((export::Stat::Atk, 100.0)));
    // Un id d'effet inconnu est gardé tel quel.
    assert_eq!(a.effects.len(), 4);
    assert!(a.effects.contains(&(999, 1.0)));
}

#[test]
fn intangible_artifacts() {
    let account = mini();
    // unit_style 98.
    assert!(
        account
            .artifacts
            .iter()
            .find(|a| a.id == 5004)
            .unwrap()
            .intangible
    );
    // Élément hors 1-5.
    assert!(
        account
            .artifacts
            .iter()
            .find(|a| a.id == 5003)
            .unwrap()
            .intangible
    );
    assert_eq!(account.artifacts.iter().filter(|a| a.intangible).count(), 2);
}

#[test]
fn engraved_relic() {
    let account = mini();
    // 7002 (type inconnu) est ignorée avec un avertissement.
    assert_eq!(account.relics.len(), 2);
    assert_eq!(account.warnings.len(), 1);
    assert_eq!(account.warnings[0], "relic 7002 ignored: unknown type 99");
    let r = account.relics.iter().find(|r| r.id == 7001).unwrap();
    assert_eq!((r.family, r.stat), (RelicFamily::Conquest, RelicStat::Atk));
    assert_eq!(r.upgrade, 3);
    assert_eq!(r.main, Some((export::Stat::AtkPct, 7.0)));
    assert_eq!((r.threshold, r.bonus), (2000.0, 1.0));
    assert_eq!(r.engraved, [1001]);
    let free = account.relics.iter().find(|r| r.id == 7003).unwrap();
    assert_eq!(
        (free.family, free.stat),
        (RelicFamily::Primal, RelicStat::Spd)
    );
    assert_eq!(free.upgrade, 6);
    assert_eq!(free.main, Some((export::Stat::DefPct, 11.0)));
    assert_eq!((free.threshold, free.bonus), (200.0, 2.0));
    assert!(free.engraved.is_empty());
}

#[test]
fn export_without_gear() {
    let text = r#"{"unit_list": [], "runes": []}"#;
    let dir = std::env::temp_dir().join("swrayon-gear-empty.json");
    std::fs::write(&dir, text).unwrap();
    let account = export::load(&dir).unwrap();
    assert!(account.artifacts.is_empty() && account.relics.is_empty());
    assert!(account.warnings.is_empty());
}

#[test]
fn tables() {
    assert_eq!(gear::effect_name(219), Some("Extra ATK"));
    assert_eq!(gear::effect_name(222), Some("CD High HP"));
    assert_eq!(gear::effect_name(300), Some("DMG Fire"));
    assert_eq!(gear::effect_name(402), Some("CD S3"));
    assert_eq!(gear::effect_name(410), Some("CD S3/S4"));
    assert_eq!(gear::effect_name(1), None);
    assert_eq!(gear::max_roll(219), Some(4.0));
    assert_eq!(gear::max_roll(222), Some(6.0));
    assert_eq!(gear::max_roll(300), Some(5.0));
    assert_eq!(gear::max_roll(402), Some(6.0));
    assert_eq!(gear::max_roll(410), Some(6.0));
    assert_eq!(gear::removal_cost(1), Some(300));
    assert_eq!(gear::removal_cost(5), Some(30_000));
    assert_eq!(gear::removal_cost(0), None);
    // Feu (2 dans l'export) est 300, Eau (1) est 301.
    assert_eq!(gear::element_effect(2, false), Some(300));
    assert_eq!(gear::element_effect(1, false), Some(301));
    assert_eq!(gear::element_effect(5, true), Some(309));
    assert_eq!(gear::element_effect(0, true), None);
}

/// Le vrai export : 830 artefacts dont 6 intangibles, 10 reliques.
#[test]
#[ignore]
fn real_export() {
    let account = export::load("data/trololol13579-5430408.json").unwrap();
    assert_eq!(account.artifacts.len(), 830);
    assert_eq!(account.artifacts.iter().filter(|a| a.intangible).count(), 6);
    assert_eq!(account.relics.len(), 10);
}
