# Périmètre V1

[← README](../README.md)

Ce que l'outil fait ou ne fait pas dans sa première version. Critère : couvrir ce que SWOP ne fait
pas (plusieurs monstres d'un coup, speed tune) sans refaire en moins bien ce qu'il fait déjà.

| Sujet | V1 | Plus tard |
|---|---|---|
| Entrée | ★ export SWEX JSON, chargé à la main | — |
| Runes | ★ optimisées, main stat projetée en +15 | projection des procs des subs < +12 |
| Artefacts | ★ optimisés aussi, main stat (HP/ATK/DEF) imposée par les critères | — |
| Pool | ★ tout le compte sauf les monstres exclus | — |
| Runes RTA | ★ séparées en jeu, donc ignorées (voir caveat) | — |
| Critères | ★ minimums durs, sets imposés, main stats slots 2/4/6, score pondéré | EHP, dégâts d'un skill |
| Répartition | ★ par priorité (mode à préciser) | — |
| Speed tune | ★ contraintes « A ≥ B + n » dans une équipe, paliers de tickrate | boosts de barre, buff de vitesse, simulation |
| Lead / tours | ★ lead choisi dans l'équipe, % de tours | — |
| Meules / gemmes | ★ suggestion minimale (à préciser) | prise en compte de l'inventaire |
| Langage | ★ Rust + rayon | — |

## Caveats

- La gestion de runes dédiée au World Arena existe depuis le patch 5.2.4 (février 2020), et le
  Siege a eu la sienne en 8.7.3. Les clés exactes de ces équipements dans l'export restent à
  vérifier sur un vrai export.
- Le niveau du Sky Tribe Totem serait lisible dans l'export (`wizard_skill_list`, `skill_id` 14) :
  à vérifier.

## Sources

- [Summoners War patches, wiki](https://summonerswar.fandom.com/wiki/Summoners_War_patches) : patch 5.2.4
- [CPG, update v8.7.3](https://consolepcgaming.com/summoners-war-v8-7-3-update-brings-siege-battle-rune-management-and-more)
- [sw forge](https://antajl.github.io/sw-forge/) : totem dans `wizard_skill_list`
- [SWOP, Microsoft Store](https://apps.microsoft.com/detail/9nblggh5f9gg)
