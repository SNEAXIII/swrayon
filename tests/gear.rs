use swrayon::bestiary::Bestiary;
use swrayon::derived::{DamageSkill, DamageUse, Derived, DerivedCriteria, Foe};
use swrayon::export::{self, Monster, Stat};
use swrayon::gear::{
    self, Artifact, DmgMods, GearEffects, Loadout, Relic, RelicBonus, RelicFamily, RelicStat,
};
use swrayon::skills::Skills;
use swrayon::stats::{self, Sheet};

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
    // Rare d'origine, monté à +15 : le jeu affiche « Rare », pas le rang actuel.
    assert_eq!(a.natural_rank, 3);
    assert_eq!(gear::rank_name(a.natural_rank), "Rare");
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

fn artifact(id: u64, slot: u8, main: (Stat, f64), effects: &[(u16, f64)]) -> Artifact {
    Artifact {
        id,
        slot,
        element: if slot == 1 { 2 } else { 0 },
        archetype: if slot == 2 { 1 } else { 0 },
        intangible: false,
        rank: 5,
        natural_rank: 5,
        level: 15,
        main: Some(main),
        effects: effects.to_vec(),
        owner: Some(1),
    }
}

fn relic(family: RelicFamily, stat: RelicStat, threshold: f64, bonus: f64) -> Relic {
    Relic {
        id: 9,
        family,
        stat,
        upgrade: 6,
        main: Some((Stat::AtkPct, 7.0)),
        threshold,
        bonus,
        engraved: vec![1],
    }
}

fn monster() -> Monster {
    Monster {
        unit_id: 1,
        master_id: 14105,
        level: 40,
        stars: 6,
        element: 3,
        base: [10000.0, 900.0, 500.0, 100.0, 15.0, 50.0, 15.0, 0.0],
        skills: vec![(5515, 4)],
    }
}

fn two_artifacts() -> [Artifact; 2] {
    [
        artifact(
            1,
            1,
            (Stat::Hp, 1500.0),
            &[(402, 12.0), (224, 10.0), (300, 9.0), (305, 3.0), (214, 2.0)],
        ),
        artifact(
            2,
            2,
            (Stat::Atk, 100.0),
            &[
                (410, 6.0),
                (219, 6.0),
                (222, 5.0),
                (223, 8.0),
                (411, 4.0),
                (400, 3.0),
            ],
        ),
    ]
}

#[test]
fn equipped_gear_of_a_unit() {
    let mut account = mini();
    let on_1001 = gear::equipped(&account, 1001);
    assert_eq!(on_1001.artifacts[0].map(|a| a.id), Some(5001));
    assert!(on_1001.artifacts[1].is_none());
    assert_eq!(on_1001.relic.map(|r| r.id), Some(7001));
    let none = gear::equipped(&account, 1002);
    assert_eq!(none, Loadout::default());
    // Un artefact intangible porté n'entre jamais dans l'équipement.
    account.artifacts.iter_mut().for_each(|a| {
        if a.id == 5004 {
            a.owner = Some(1002);
        }
    });
    assert_eq!(gear::equipped(&account, 1002).artifacts, [None, None]);
}

#[test]
fn sheet_with_two_artifacts_and_a_relic() {
    let m = monster();
    let [a1, a2] = two_artifacts();
    let r = relic(RelicFamily::Conquest, RelicStat::Atk, 1000.0, 1.0);
    let loadout = Loadout {
        artifacts: [Some(&a1), Some(&a2)],
        relic: Some(&r),
    };
    let bare = stats::sheet_with_intangible(&m, &[]);
    let sheet = stats::sheet_with_gear(&m, &[], &loadout);
    // PV +1 500 fixes ; ATK +100 fixes et +7 % de la base (900) = 63.
    assert_eq!(sheet[Sheet::Hp], bare[Sheet::Hp] + 1500.0);
    assert_eq!(sheet[Sheet::Atk], bare[Sheet::Atk] + 163.0);
    assert_eq!(sheet[Sheet::Def], bare[Sheet::Def]);
    // Sans équipement, la fiche est celle d'avant.
    assert_eq!(stats::sheet_with_gear(&m, &[], &Loadout::default()), bare);
    assert_eq!(GearEffects::of(&m, &loadout).apply(bare), sheet);
}

#[test]
fn relic_bonus_is_floored_per_threshold() {
    let at = |atk: f64| {
        let mut combat = [0.0; 8];
        combat[Sheet::Atk] = atk;
        combat[Sheet::Spd] = 250.0;
        combat
    };
    let conquest = relic(RelicFamily::Conquest, RelicStat::Atk, 1000.0, 2.0);
    let dmg = |atk| gear::relic_bonus(&conquest, &at(atk)).dmg_pct;
    assert_eq!(
        (dmg(999.9), dmg(1000.0), dmg(2999.0), dmg(3000.0)),
        (0.0, 2.0, 4.0, 6.0)
    );
    // La stat lue est la vitesse de combat pour une relique qui la lit.
    let timeless = relic(RelicFamily::Timeless, RelicStat::Spd, 100.0, 3.0);
    assert_eq!(
        gear::relic_bonus(&timeless, &at(0.0)),
        RelicBonus {
            def_pct: 6.0,
            ..RelicBonus::default()
        }
    );
    let valiant = relic(RelicFamily::Valiant, RelicStat::Spd, 100.0, 1.0);
    assert_eq!(gear::relic_bonus(&valiant, &at(0.0)).atk_pct, 2.0);
    let primal = relic(RelicFamily::Primal, RelicStat::Spd, 125.0, 1.5);
    assert_eq!(gear::relic_bonus(&primal, &at(0.0)).hp_pct, 3.0);
    let resolute = relic(RelicFamily::Resolute, RelicStat::Atk, 500.0, 1.0);
    assert_eq!(gear::relic_bonus(&resolute, &at(1700.0)).reduction, 3.0);
    let restore = relic(RelicFamily::Restore, RelicStat::Hp, 1.0, 1.0);
    assert_eq!(
        gear::relic_bonus(&restore, &at(1700.0)),
        RelicBonus::default()
    );
}

#[test]
fn damage_mods_add_up() {
    let [a1, a2] = two_artifacts();
    let mods = DmgMods::of(&Loadout {
        artifacts: [Some(&a1), Some(&a2)],
        relic: None,
    });
    // 402 sur S3 ; 410 sur S3 et S4 ; 400 sur S1.
    assert_eq!(mods.skill_cd, [3.0, 0.0, 18.0, 6.0]);
    assert_eq!(mods.first_hit_cd, 4.0);
    assert_eq!(mods.single_cd, 10.0);
    assert_eq!((mods.high_hp_cd, mods.low_hp_cd), (5.0, 8.0));
    assert_eq!(mods.additional, [0.0, 6.0, 0.0, 0.0]);
    // 300 : dégâts sur un ennemi Feu (id 2 de l'export).
    assert_eq!(mods.dmg_vs(Some("Fire")), 9.0);
    assert_eq!(mods.dmg_vs(Some("Water")), 0.0);
    assert_eq!(mods.dmg_vs(None), 0.0);
    assert_eq!(mods.element_received[1], 3.0);
    assert_eq!(mods.cd_received, 2.0);
    assert_eq!(
        mods.additional_per_hit(10_000.0, 2000.0, 500.0, 100.0),
        120.0
    );
    assert_eq!(DmgMods::of(&Loadout::default()), DmgMods::default());
}

#[test]
fn derived_damage_counts_gear() {
    let skills = Skills::load("tests/fixtures/mini_skills.json").unwrap();
    let m = monster();
    let skill = DamageSkill::new(skills.get(5515).unwrap(), &m).unwrap();
    assert_eq!((skill.slot, skill.aoe), (3, false));
    let [a1, a2] = two_artifacts();
    let r = relic(RelicFamily::Conquest, RelicStat::Atk, 1000.0, 1.0);
    let base = DerivedCriteria {
        combat_pct: [25.0, 25.0, 25.0],
        cd_points: 25.0,
        uses: vec![DamageUse {
            skill,
            casts: 1,
            foes: vec![Foe {
                hp: 238_620.0,
                def: 2208.0,
                element: "Fire".into(),
                spd: 90.0,
            }],
        }],
        assume_crit: true,
        ..DerivedCriteria::default()
    };
    let mut c = base.clone();
    c.gear = GearEffects::of(
        &m,
        &Loadout {
            artifacts: [Some(&a1), Some(&a2)],
            relic: Some(&r),
        },
    );
    let mut sheet = m.base;
    sheet[Sheet::Atk] = 2500.0;
    sheet[Sheet::Cd] = 150.0;
    // ATK de combat 2 500 + 900 × 25 % = 2 725 ; Conquest : floor(2 725 / 1 000) × 1 = +2 %.
    // Formule 7,2 × 2 725 + 0,15 × 238 620 = 55 413.
    // CD 150 + 25 + 18 (402 et 410 sur S3) + 10 (224, cible unique) + 5 (222, PV pleins) + 4
    // (411, le seul coup est le premier) = 212 ; (1 + 0,2 + 2,12) × (1 + 0,09 (Feu) + 0,02) ×
    // 1000 / 9 028,976, plus 6 % de l'ATK (163,5).
    let dmg_of = |c: &DerivedCriteria| c.values(&m, &sheet, 120.0)[Derived::Dmg as usize];
    let expected = 55_413.0 * 3.32 * 1.11 * 1000.0 / 9_028.976 + 163.5;
    let dmg = dmg_of(&c);
    assert!((dmg - expected).abs() < 1e-6, "{dmg} != {expected}");
    // Sans équipement, rien ne change : 55 413 × 2,95 × 1000 / 9 028,976.
    let plain = dmg_of(&base);
    assert!((plain - 18_104.860_396_129_08).abs() < 1e-6, "{plain}");

    // Trois coups : le CD 411 ne touche que le 1er, les dégâts en plus comptent à chaque coup.
    let mut three = c.clone();
    three.uses[0].skill.hits = 3;
    let hit = |cd: f64| 55_413.0 * (1.2 + cd) * 1.11 * 1000.0 / 9_028.976;
    let expected = 2.0 * hit(2.08) + hit(2.12) + 3.0 * 163.5;
    let dmg = dmg_of(&three);
    assert!((dmg - expected).abs() < 1e-6, "{dmg} != {expected}");

    // Cibles à 30 % de PV : 222 vaut 5 × 0,3, 223 vaut 8 × 0,7 ; la formule lit les PV max.
    let mut low = c.clone();
    low.target_low_hp = Some(30.0);
    let cd = 2.12 - 0.05 + 0.05 * 0.3 + 0.08 * 0.7;
    let expected = 55_413.0 * (1.2 + cd) * 1.11 * 1000.0 / 9_028.976 + 163.5;
    let dmg = dmg_of(&low);
    assert!((dmg - expected).abs() < 1e-6, "{dmg} != {expected}");
}

/// Teshar sur le vrai export : 3 854 d'ATK de fiche (1 098 de base, runes, +200 des deux artefacts
/// et +7 % de la base de la relique).
#[test]
#[ignore]
fn teshar_sheet_atk_with_gear() {
    let account = export::load("data/trololol13579-5430408.json").unwrap();
    let bestiary = Bestiary::load("data/bestiary.json").unwrap();
    let ids = bestiary.find("Teshar");
    let m = account
        .monsters
        .iter()
        .find(|m| ids.contains(&m.master_id))
        .expect("Teshar in the export");
    let worn: Vec<_> = account
        .runes
        .iter()
        .filter(|r| r.owner == Some(m.unit_id))
        .collect();
    let loadout = gear::equipped(&account, m.unit_id);
    assert!(loadout.relic.is_some());
    let sheet = stats::sheet_with_gear(m, &worn, &loadout);
    // 3 853,76 : le jeu affiche l'arrondi (le plan disait « floor »).
    assert_eq!(sheet[Sheet::Atk].round(), 3854.0, "{}", sheet[Sheet::Atk]);
}
