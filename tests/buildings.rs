use swrayon::export::Buildings;

/// Niveaux d'un compte réel (2026-12-16) : Ancient Sword 6, Water Sanctuary 2, Fire Sanctuary 9,
/// Fallen Ancient Guardian 10 (CD +12), Guardstone 10, Crystal Altar 2.
#[test]
fn building_levels_give_their_bonus() {
    let b = Buildings {
        levels: vec![(9, 6), (16, 2), (15, 9), (31, 10), (4, 10), (8, 2), (6, 13)],
    };
    assert_eq!(b.atk_pct("Water"), 8.0);
    assert_eq!(b.atk_pct("Fire"), 15.0);
    assert_eq!(b.atk_pct("Light"), 6.0);
    assert_eq!(b.cd_points(), 12.0);
    assert_eq!(b.def_pct(), 10.0);
    assert_eq!(b.hp_pct(), 2.0);
}

/// Au niveau 20, l'ancien maximum : +20 % (PV, ATK, DEF), +21 % au Sanctuaire, CD +25.
#[test]
fn max_buildings_are_the_old_hard_coded_bonus() {
    let b = Buildings::max();
    assert_eq!(b.atk_pct("Water"), 41.0);
    assert_eq!((b.hp_pct(), b.def_pct(), b.cd_points()), (20.0, 20.0, 25.0));
    assert_eq!(Buildings::default().atk_pct("Water"), 0.0);
}
