# Cohérence de runes

> Statut : **décidé** le 2026-12-07, sauf les valeurs basses des gemmes et meules (en attente). Un outil qui juge chaque rune du compte : garder,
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
| Sub gemmée | ★ **la pire, si la cohérence gagne ≥ 1 roll** : hors archétype d'abord, puis stat fixe, puis plus petit roll ; remplacée par la meilleure stat absente de l'archétype ; une rune déjà gemmée ne regemme que sa sub gemmée | toujours la pire ; seulement hors archétype |
| Verdicts | ★ **Monter** (sous +12, archétype atteignable), **Garder**, **Gemmer** (sub et stat), **Meuler** (stat), **Vendre** (cohérence trop basse même après la meilleure gemme et les meules max ; seuil réglable) | garder / vendre seul ; aucun verdict |
| Archétypes | ★ **les 10 ci-dessous**, y compris lents (Leo ultra slow) et PvE max DPS | 3 archétypes ; ceux de SW Forge ; fusionner les scaleurs ; contrôle lent |
| SPD dans un archétype lent | ★ **néfaste** : elle retire autant qu'un roll utile rapporte, et c'est la première sub à gemmer | inutile (0) |
| Stats fixes | ★ **ce qu'elles valent sur un monstre de référence** : 15 000 PV, 1 000 ATK, 800 DEF de base ; une fixe devient un % de cette base, puis des rolls (ATK +20 = 2 % = 0,25 roll de 8 %) | un demi-roll forfaitaire |
| Main stat des slots 2/4/6 | ★ **doit servir l'archétype**, sinon l'archétype est exclu pour cette rune ; les mains des slots 1/3/5 (fixes) ne comptent pas | simple pénalité |
| Base des verdicts | ★ deux chiffres : **cohérence** (part des rolls utiles) et **valeur** (rolls utiles ÷ 8, ceux d'une rune parfaite) ; **Vendre** si la valeur, même après la meilleure gemme et les meules max, reste sous **50 %** (réglable) | cohérence seule ; aucun verdict |
| Monter | ★ **si tout est encore possible** : en supposant que tous les rolls restants tombent sur des stats utiles, la rune peut encore passer le seuil de vente | toujours jusqu'à +12 ; aucun verdict |
| Runes antiques | ★ **maximums normaux** : une antique peut dépasser 100 % de valeur ; ses gemmes et meules proposées sont antiques | maximums antiques |
| Runes équipées | ★ **« À remplacer »** avec le monstre qui la porte, au lieu de « Vendre » ; une rune verrouillée en jeu (`rune_lock_list`) n'est jamais à vendre | vendre comme les autres ; inventaire seul |
| Sortie | ★ **CLI + onglet GUI** : `swrayon coherence <export>` (tableau trié par verdict puis valeur) ; onglet « Runes » avec filtres verdict, slot, set, archétype, équipée, et le détail gemme et meules | CLI seule ; CLI + CSV |
| Meuler | ★ sur une rune gardée, une sub meulable **utile** à l'archétype, si une meule légendaire (antique pour une antique) ajoute **≥ ½ roll** ; triées par gain | toujours la meilleure meule |
| Sets de remplissage | ★ **pas de verdict automatique** : l'outil affiche la cohérence et le rang de la rune, l'utilisateur décide | seuil plus haut ; même seuil ; toujours vendre |

## Archétypes

Validés le 2026-12-07. Une stat de l'archétype compte ses rolls (valeur ÷ roll max) ; une stat
fixe compte en % du monstre de référence (15 000 PV, 1 000 ATK, 800 DEF) ; une stat hors archétype
0. Pour un archétype **lent**, la SPD compte **contre** la rune.

| Archétype | Stats utiles | Contenu | Sets typiques |
|---|---|---|---|
| Nuker PvE | ATK%, CR, CD, SPD, ATK | PvE | Rage, Fatal, Blade, Will |
| Nuker rapide | SPD, ATK%, CR, CD | PvE, PvP | Violent, Swift, Rage, Will |
| Nuker lent | ATK%, CR, CD, ATK ; SPD contre | PvP Leo | Rage, Fatal, Blade |
| Scaleur PV | PV%, CR, CD, SPD, PV | PvE, PvP | Rage, Fatal, Blade, Violent |
| Scaleur DEF | DEF%, CR, CD, SPD, DEF | PvE, PvP | Rage, Blade, Violent |
| Bruiser | PV%, DEF%, CR, CD, SPD | PvP | Violent, Will, Vampire, Revenge |
| Tank rapide | SPD, PV%, DEF%, RES | PvP | Violent, Will, Endure, Nemesis, Swift |
| Tank lent | PV%, DEF%, RES, PV, DEF ; SPD contre | PvP Leo | Endure, Shield, Revenge |
| Contrôle | SPD, ACC, PV%, DEF% | PvE, PvP | Violent, Despair, Focus, Swift, Will |
| Support | SPD, PV%, DEF%, RES | PvE, PvP | Swift, Violent, Will, Nemesis |

Sets, selon l'utilisateur :

- **PvE** : Rage, Blade, Will, Fatal.
- **PvP** : Endure, Focus, Will, Violent, Nemesis, Revenge, Swift, Despair ; parfois Vampire,
  Shield.
- **Remplissage** : Energy, Guard, et par défaut Destroy, Seal, Fight, Determination, Enhance,
  Accuracy, Tolerance ; acceptés en set cassé si la rune est excellente.
- **Intangible** : complète n'importe quel set, donc compte pour tous les contenus.

## Questions ouvertes

- Valeurs basses des gemmes et meules, normales et antiques : l'utilisateur cherche une source.
  D'ici là, max − 30 %.

## Sources

- [SW Forge](https://antajl.github.io/sw-forge/) — lu le 2026-12-07, sans date ni version.
- [Tomlora/SummonersWars_ScoringRunage_Dashboard](https://github.com/Tomlora/SummonersWars_ScoringRunage_Dashboard) — `fonctions/runes.py`, `SW python/grind_runes.py`.
- [sw-database, rune selling guide](https://www.sw-database.com/post/rune-selling-guide) — 2025-01-19.
- [BlueStacks, rune management endgame](https://www.bluestacks.com/blog/game-guides/summoners-war-sky-arena/sw-rune-management-guide-en.html) — 2021-03-02.
- [Wiki Fandom, Enchanted Gem](https://summonerswar.fandom.com/wiki/Enchanted_Gem) — refuse les accès automatiques.
- Export `JSON_JESSJESS.json` du 2026-12-03.
