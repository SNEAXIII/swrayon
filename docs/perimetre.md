# Périmètre V1

[← README](../README.md)

Ce que l'outil fait ou ne fait pas dans sa première version. Critère : couvrir ce que SWOP ne fait
pas (plusieurs monstres d'un coup, speed tune) sans refaire en moins bien ce qu'il fait déjà.

| Sujet | V1 | Plus tard |
|---|---|---|
| Entrée | ★ export SWEX JSON, chargé à la main | — |
| Runes | ★ optimisées, main stat projetée en +15 ; seuil d'amélioration du pool réglable (+12 par défaut) | projection des procs des subs < +12 |
| Artefacts | ignorés : leurs stats ne comptent pas | optimisés avec les runes, reliques ([fiche](artefacts-reliques.md)) |
| Pool | ★ tout le compte sauf les monstres exclus | — |
| Runes RTA / Siege | ★ séparées en jeu, donc ignorées (voir caveat) | build RTA dédié |
| Critères | ★ minimums durs, sets imposés, main stats slots 2/4/6, score pondéré | E.HP et dégâts d'un skill en minimum et en poids ([fiche](ehp-degats.md)) |
| Répartition | ★ mode priorité (exact, retour en arrière, simulation sans cut) et mode équilibré (échanges locaux) | — |
| Speed tune | ★ contraintes « A ≥ B + n » dans une équipe, paliers de tickrate | boosts de barre, buff de vitesse |
| Lead / bonus | ★ lead choisi dans l'équipe ; bonus de vitesse du compte de 15 % (ex-totem, réglable) | — |
| Meules / gemmes | ★ une suggestion de meule par rune, sans regarder l'inventaire ; gemmes coupées | gemmes sûres (tâche 0e), inventaire |
| Résultat | ★ build par monstre avec la provenance de chaque rune, stats finales, coût de retrait par monstre, liste des donneurs | liste ordonnée des déplacements |
| Interface | ★ CLI native ([fiche](interface.md)) | Tauri sur le même moteur |

## Caveats

- La gestion de runes dédiée au World Arena existe depuis le patch 5.2.4 (février 2020), et le
  Siege a eu la sienne en 8.7.3. L'export les range à part (`world_arena_rune_equip_list`,
  `guildsiege_defense_deck_*`) : vérifié le 2026-11-25.
- Le bâtiment Sky Tribe Totem n'existe plus, mais son +15 % de vitesse vit dans les compétences
  d'invocateur (patch 8.1.4) : voir [tours.md](tours.md).
- Le mode équilibré ne garantit pas l'optimum global : c'est un raccourci assumé.

## Sources

- [Summoners War patches, wiki](https://summonerswar.fandom.com/wiki/Summoners_War_patches) : patch 5.2.4
- [CPG, update v8.7.3](https://consolepcgaming.com/summoners-war-v8-7-3-update-brings-siege-battle-rune-management-and-more)
- [SWOP, Microsoft Store](https://apps.microsoft.com/detail/9nblggh5f9gg)
