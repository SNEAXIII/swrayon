# Cohérence de runes

> Statut : **en exploration** (2026-12-07). Un outil qui juge chaque rune du compte : garder,
> vendre, meuler, et surtout **quelle gemme poser sur quelle rune** pour la rendre cohérente.
> Retour au [README](../README.md).

## Ce qui existe

| Outil | Ce qu'il fait | Ce qui lui manque |
|---|---|---|
| [SW Forge](https://antajl.github.io/sw-forge/) | Lit l'export SWEX, classe chaque rune dans un rôle (Fast CC, Classic DPS, Bomber, Tank, Bruiser, Slow DPS), verdict Upgrade / Finish / Keep / Gem / Grind / Reapp / Sell, « Forge Score » avec synergies main-sub et sub-sub | dit « Gem » sans dire **quelle** gemme ni sur quelle sub, ignore l'inventaire de gemmes |
| [Tomlora, Scoring Runage](https://github.com/Tomlora/SummonersWars_ScoringRunage_Dashboard) | Efficacité, efficacité max atteignable avec meules et gemmes, meules et gemmes manquantes par set | pas de rôle : une gemme SPD sur une rune de tank et une rune de nuker comptent pareil |
| [Rune Lens](https://summonerswar.fandom.com/wiki/Community_Resources) | Overlay en jeu garder / vendre / monter | fermé, pas d'export |
| [Guide sw-database](https://www.sw-database.com/post/rune-selling-guide) (2025) | Règles de vente par stade du compte | aucune règle chiffrée de cohérence ; « synchronized stats » en fin de jeu, sans définition |
| swrayon | Score par monstre, suggestion de meule par rune | gemmes coupées (tâche 0e), aucune vue rune par rune |

## Données de l'export

Compte de référence (`JSON_JESSJESS.json`) :

- **4 541 runes** : 1 379 dans l'inventaire, 3 162 équipées ; 4 403 6★ normales, **125 antiques**
  (74 légendaires, 51 héroïques d'origine).
- Rareté d'origine dans `extra` : 1 à 5, et 11 à 15 pour les antiques.
- Chaque sub : `[stat, valeur, gemme 0/1, meule]` ; la valeur réelle est valeur + meule.
- **`rune_craft_item_list`** : le stock de gemmes et de meules. `craft_type` 1 gemme, 2 meule,
  3 gemme immémoriale, 4 meule immémoriale, 5 gemme antique, 6 meule antique.
  `craft_type_id` = set × 10 000 + stat × 100 + rareté (4 héroïque, 5 légendaire, 14/15 antique).
  Sur ce compte : ~2 300 gemmes, ~1 500 meules, ~400 gemmes et ~250 meules antiques.
- `rune_lock_list` : les runes verrouillées en jeu.

## Gemmes et meules

Règles (à confirmer en jeu quand c'est marqué ?) :

- Une gemme **remplace** une sub par une autre stat ; une meule **ajoute** à une sub.
- Rune +12 minimum ; une seule sub gemmée par rune, et une rune déjà gemmée ne peut regemmer que
  cette sub.
- La gemme ne peut pas donner une stat déjà présente (main, innée ou autre sub).
- La gemme est **du set de la rune** ; l'immémoriale va sur tous les sets.
- Meules : seulement PV, PV%, ATK, ATK%, DEF, DEF%, SPD.
- ? Les runes antiques ne prennent que les gemmes et meules antiques, et inversement (cohérent
  avec l'export : aucune gemme > 10 SPD sur une rune normale).

Maximums (Tomlora, recoupés avec l'export) :

| Stat | Gemme héroïque | Gemme légendaire | Gemme antique héro. | Gemme antique lég. | Meule héroïque | Meule légendaire | Meule antique (vue) |
|---|---|---|---|---|---|---|---|
| PV | 420 | 580 | 480 | 640 | 450 | 550 | 448+ |
| PV% | 11 | 13 | 13 | 15 | 7 | 10 | 12 |
| ATK | 30 | 40 | 34 | 44 | 22 | 30 | 33 |
| ATK% | 11 | 13 | 13 | 15 | 7 | 10 | 12 |
| DEF | 30 | 40 | 34 | 44 | 22 | 30 | — |
| DEF% | 11 | 13 | 13 | 15 | 7 | 10 | 9+ |
| SPD | 8 | 10 | 9 | 11 | 4 | 5 | 6 |
| CR | 7 | 9 | 8 | 10 | — | — | — |
| CD | 8 | 10 | 10 | 12 | — | — | — |
| RES | 9 | 11 | 11 | 13 | — | — | — |
| ACC | 9 | 11 | 11 | 13 | — | — | — |

Minimums : **inconnus** (l'export montre au plus bas SPD 4, CR 3, CD 4, ATK% 4 sur des gemmes
posées). Il faut une source.

## Décisions

| Question | Choix | Écarté |
|---|---|---|
| Cohérence | ★ **un archétype par rune** (le « rôle » d'une rune ; « rôle » est déjà pris par le phénotype d'un monstre) : familles de stats fixes, SPD utile partout ; cohérence = part des rolls qui servent le meilleur archétype de la rune | par monstre du compte (une rune ne vaut rien sans monstre qui la veut) ; score de synergie sans rôle (Forge Score) |
| Gemme proposée | ★ **idéale, sans stock** : la sub à remplacer et la stat qui la remplace, sans regarder l'inventaire | selon le stock (plus juste, plus lourd : set de la gemme, rareté, partage entre runes) |
| Forme | ★ **dans swrayon** : `swrayon coherence <export>` et un onglet « Runes » dans la GUI | outil à part |
| Valeurs basses des gemmes et meules | en attente d'une source (l'utilisateur demande) ; d'ici là, **max − 30 %**, marqué provisoire | — |

## Questions ouvertes

- Liste exacte des archétypes et de leurs stats.
- Quelle sub remplacer, et à partir de quel gain une gemme vaut la peine.
- Verdicts proposés (garder, gemmer, meuler, vendre…) et leurs seuils.
- Archétype imposé ou suggéré par le set (Rage, Fatal → Nuker ; Despair → Contrôle…).
- Runes antiques : rolls plus hauts, donc normalisés par leurs propres maximums.

## Sources

- [SW Forge](https://antajl.github.io/sw-forge/) — lu le 2026-12-07, sans date ni version.
- [Tomlora/SummonersWars_ScoringRunage_Dashboard](https://github.com/Tomlora/SummonersWars_ScoringRunage_Dashboard) — `fonctions/runes.py`, `SW python/grind_runes.py`.
- [sw-database, rune selling guide](https://www.sw-database.com/post/rune-selling-guide) — 2025-01-19.
- [BlueStacks, rune management endgame](https://www.bluestacks.com/blog/game-guides/summoners-war-sky-arena/sw-rune-management-guide-en.html) — 2021-03-02.
- [Wiki Fandom, Enchanted Gem](https://summonerswar.fandom.com/wiki/Enchanted_Gem) — refuse les accès automatiques.
- Export `JSON_JESSJESS.json` du 2026-12-03.
