# Ce que contient l'export

[← README](../README.md)

Relevé sur un vrai export SWEX le 2026-11-25. Le fichier est rangé dans `data/`, que git ignore.

| Clé | Contenu | Usage V1 |
|---|---|---|
| `unit_list[]` | 133 monstres : stats de base (`con`×15 = PV, `atk`, `def`, `spd`…), `runes[]`, `artifacts[]` | ★ monstres et runes équipées |
| `runes[]` | 1 783 runes libres | ★ pool |
| `unit_list[].runes[]` | 374 runes équipées (`occupied_type` 1) | ★ pool, sauf exclusions |
| `unit_list[].artifacts[]` | 121 artefacts équipés : `pri_effect`, `sec_effects` | ignorée ; à venir : pool ([fiche](artefacts-reliques.md)) |
| `artifacts[]` | 709 artefacts libres, tous légendaires +15 | ignorée ; à venir : pool |
| `unit_list[].relics[]` | la relique gravée sur le monstre (3 monstres) | ignorée ; à venir |
| `world_arena_rune_equip_list` | 141 runes RTA sur 30 monstres | ignorée |
| `world_arena_artifact_equip_list` | artefacts RTA | ignorée |
| `guildsiege_defense_deck_*` | vide sur ce compte | ignorée |
| `wizard_skill_list` | 20 compétences d'invocateur, toutes niveau 20 | à préciser |
| `deco_list` | 14 décorations avec `master_id` et `level` (tours) | à vérifier : encore actives ? |
| `relics[]` | 10 reliques (relevé du 2026-12-11), dont 3 gravées | ignorée ; à venir |
| `rune_lock_list` | 661 verrous en jeu (`lock_type` 1/3/4) | ignorée |
| `rune_craft_item_list` | 823 meules et gemmes | ignorée en V1 |
| `session_key` | **jeton de session du compte** | jamais lu, jamais commité |

## Taille de la recherche

2 157 runes, dont 1 261 en 6★ à +12 ou plus :

| Slot | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| Runes 6★ ≥ +12 | 290 | 125 | 346 | 121 | 281 | 98 |

Le seuil +12 est le défaut du pool et se règle : les 849 runes à +9 ou moins n'ont pas tous leurs
procs de substats.

Sans filtre, ça fait ~4·10¹⁴ combinaisons pour **un** monstre. La recherche ne tient que grâce à
l'élagage : main stats imposées en 2/4/6, sets, minimums, et branch & bound sur le score. Machine
cible : i7-13620H, 16 threads.

## Caveats

- Le bonus de vitesse de l'ancien totem vit dans les compétences d'invocateur (`skill_id` 14,
  niveau 20 sur ce compte). swrayon prend 15 % par défaut, réglable par `bonus_vitesse`.
- Les runes anciennes ont `class` 15/16 : le nombre d'étoiles est `class % 10`.

## Sources

- [sw forge](https://antajl.github.io/sw-forge/) : totem dans `wizard_skill_list`, `skill_id` 14
