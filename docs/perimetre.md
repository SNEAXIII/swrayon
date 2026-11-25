# Périmètre V1

[← README](../README.md)

Ce que l'outil fait ou ne fait pas dans sa première version. Critère : couvrir ce que SWOP ne fait
pas (plusieurs monstres d'un coup, speed tune) sans refaire en moins bien ce qu'il fait déjà.

| Sujet | V1 | Plus tard |
|---|---|---|
| Entrée | ★ export SWEX JSON, chargé à la main | — |
| Runes | ★ optimisées, main stat projetée en +15 | projection des procs des subs < +12 |
| Artefacts | ★ ceux équipés comptent dans les stats, non optimisés ([piste](piste-artefacts.md)) | optimisation |
| Pool | ★ tout le compte sauf les monstres exclus | — |
| Runes RTA / Siege | ★ séparées en jeu, donc ignorées (voir caveat) | build RTA dédié |
| Critères | ★ minimums durs, sets imposés, main stats slots 2/4/6, score pondéré | EHP, dégâts d'un skill |
| Répartition | ★ mode glouton et mode équilibré (échanges locaux) | — |
| Speed tune | ★ contraintes « A ≥ B + n » dans une équipe, paliers de tickrate | boosts de barre, buff de vitesse, simulation |
| Lead / bonus | ★ lead choisi dans l'équipe ; bonus du compte lus dans l'export, écrasables | — |
| Meules / gemmes | ★ une suggestion par rune après la recherche, sans regarder l'inventaire | prise en compte de l'inventaire |
| Résultat | ★ build par monstre avec la provenance de chaque rune, stats finales, coût de retrait par monstre, liste des donneurs | liste ordonnée des déplacements |
| Interface | ★ CLI native ([fiche](interface.md)) | Tauri sur le même moteur |

## Caveats

- La gestion de runes dédiée au World Arena existe depuis le patch 5.2.4 (février 2020), et le
  Siege a eu la sienne en 8.7.3. Les clés exactes de ces équipements dans l'export restent à
  vérifier sur un vrai export.
- Le bâtiment Sky Tribe Totem n'existe plus : la v8.1.4 a converti les bonus des bâtiments en
  compétences d'invocateur. L'export garde le bonus de vitesse dans `wizard_skill_list`
  (`skill_id` 14). À vérifier sur un vrai export.
- Le mode équilibré ne garantit pas l'optimum global : c'est un raccourci assumé.

## Sources

- [Summoners War patches, wiki](https://summonerswar.fandom.com/wiki/Summoners_War_patches) : patch 5.2.4
- [CPG, update v8.7.3](https://consolepcgaming.com/summoners-war-v8-7-3-update-brings-siege-battle-rune-management-and-more)
- [summonerswar.com, v8.1.4](https://summonerswar.com/en/skyarena/news/list/4673) : bâtiments convertis en compétences d'invocateur
- [sw forge](https://antajl.github.io/sw-forge/) : totem dans `wizard_skill_list`
- [SWOP, Microsoft Store](https://apps.microsoft.com/detail/9nblggh5f9gg)
