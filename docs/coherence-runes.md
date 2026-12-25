# Cohérence de runes

> Statut : **implémenté** le 2026-12-07 : `cargo coherence [--export <file>] [--sell <percent>]`
> et l'onglet « Runes » de la GUI ([plan](plans/2026-12-07-coherence-runes.md)). Un outil qui juge chaque rune du compte : garder,
> vendre, meuler, et surtout **quelle gemme poser sur quelle rune** pour la rendre cohérente.
> Retour au [README](../README.md).
>
> Valeur espérée par archétype et grille archétype × slot : 2026-12-11
> ([plan](plans/2026-12-11-runes-par-archetype.md)).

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

Règles :

- Une gemme **remplace** une sub par une autre stat. Rune **+12** minimum, une seule sub gemmée par
  rune ; la sub gemmée peut être regemmée. Pas de stat déjà présente (main, innée ou autre sub).
- La sub remplacée **perd ses montées** : la nouvelle ne vaut que la valeur de la gemme. Gemmer une
  sub qui a pris 2 montées coûte donc ces 2 rolls.
- Une meule **s'ajoute** à la valeur de base d'une sub ; une nouvelle meule sur une sub déjà
  meulée garde **la plus haute** des deux meules, sans les cumuler. Les montées de niveau ne
  touchent pas la meule.
- Gemmer une sub meulée efface sa meule ; une pierre de réévaluation efface gemmes et meules.
- Gemmes et meules sont **du set de la rune** ; les immémoriales (Labyrinthe de Tartare) vont sur
  tous les sets.
- Les gemmes et meules **antiques** ne vont que sur les runes antiques, et vont plus haut.
- Meules : seulement PV, PV%, ATK, ATK%, DEF, DEF%, SPD (gacha.gg liste aussi CR, CD, RES, ACC,
  contredit par Spokland et par l'export : aucune meule sur ces stats).

**Gemmes** (wiki Fandom collé par l'utilisateur, identique à gacha.gg) :

| Stat | Héroïque | Légendaire | Antique héro. (max) | Antique lég. (max) |
|---|---|---|---|---|
| PV | 290–420 | 400–580 | 480 | 640 |
| PV%, ATK%, DEF% | 7–11 | 9–13 | 13 | 15 |
| ATK, DEF | 20–30 | 28–40 | 34 | 44 |
| SPD | 5–8 | 7–10 | 9 | 11 |
| CR | 4–7 | 6–9 | 8 | 10 |
| CD | 5–8 | 7–10 | 10 | 12 |
| RES, ACC | 6–9 | 8–11 | 11 | 13 |

**Meules** (Spokland ; maximums antiques de gacha.gg) :

| Stat | Héroïque | Légendaire | Antique héro. (max) | Antique lég. (max) |
|---|---|---|---|---|
| PV | 230–450 | 430–550 | 510 | 610 |
| PV%, ATK%, DEF% | 4–7 | 5–10 | 9 | 12 |
| ATK, DEF | 12–22 | 18–30 | 26 | 34 |
| SPD | 3–4 | 4–5 | 5 | 6 |

Le minimum des antiques n'est publié nulle part : l'outil prend celui de la même rareté normale
(prudent). Recoupé avec l'export : meules antiques vues jusqu'à ATK% 12, SPD 6, ATK 33 ; gemmes
antiques jusqu'à SPD 11 ; aucune gemme normale au-dessus des maximums légendaires.

## Décisions

| Question | Choix | Écarté |
|---|---|---|
| Cohérence | ★ **un archétype par rune** (le « rôle » d'une rune ; « rôle » est déjà pris par le phénotype d'un monstre) : familles de stats fixes, SPD utile partout ; cohérence = part des rolls qui servent le meilleur archétype de la rune | par monstre du compte (une rune ne vaut rien sans monstre qui la veut) ; score de synergie sans rôle (Forge Score) |
| Gemme proposée | ★ **idéale, sans stock** : la sub à remplacer et la stat qui la remplace, sans regarder l'inventaire | selon le stock (plus juste, plus lourd : set de la gemme, rareté, partage entre runes) |
| Forme | ★ **dans swrayon** : `swrayon coherence <export>` et un onglet « Runes » dans la GUI | outil à part |
| Valeur d'une gemme ou meule proposée | ★ **valeur basse** de la fourchette légendaire (antique pour une rune antique, avec le minimum normal) ; une meule ne compte que ce qu'elle ajoute au-dessus de la meule déjà posée | valeur moyenne ; valeur haute |
| Sub gemmée | ★ **la pire, si la cohérence gagne ≥ 1 roll** : hors archétype d'abord, puis stat fixe, puis plus petit roll ; remplacée par la meilleure stat absente de l'archétype ; une rune déjà gemmée ne regemme que sa sub gemmée | toujours la pire ; seulement hors archétype |
| Verdicts | ★ **Monter** (sous +12, archétype atteignable), **Garder**, **Gemmer** (sub et stat), **Meuler** (stat), **Vendre** (cohérence trop basse même après la meilleure gemme et les meules max ; seuil réglable) | garder / vendre seul ; aucun verdict |
| Archétypes | ★ **les 10 ci-dessous**, y compris lents (Leo ultra slow) et PvE max DPS | 3 archétypes ; ceux de SW Forge ; fusionner les scaleurs ; contrôle lent |
| SPD dans un archétype lent | ★ **néfaste** : elle retire autant qu'un roll utile rapporte, et c'est la première sub à gemmer | inutile (0) |
| Stats fixes | ★ **ce qu'elles valent sur un monstre de référence** : 15 000 PV, 1 000 ATK, 800 DEF de base ; une fixe devient un % de cette base, puis des rolls (ATK +20 = 2 % = 0,25 roll de 8 %) | un demi-roll forfaitaire |
| Main stat des slots 2/4/6 | ★ **doit servir l'archétype**, sinon l'archétype est exclu pour cette rune ; les mains des slots 1/3/5 (fixes) ne comptent pas | simple pénalité |
| Base des verdicts | ★ deux chiffres : **cohérence** (part des rolls utiles) et **valeur** (rolls utiles ÷ 8, ceux d'une rune parfaite) ; **Vendre** si la valeur, même après la meilleure gemme et les meules max, reste sous **90 %** (réglable ; 50 % au départ, relevé quand le potentiel est devenu le potentiel max) | cohérence seule ; aucun verdict |
| Monter | ★ **si tout est encore possible** : potentiel max = chaque palier restant compte 1 roll utile, plus la meilleure gemme et les meules au max (décidé le 2026-12-07 après un cas réel : une rune +9 se vendait plus vite qu'une +12 équivalente) | toujours jusqu'à +12 ; aucun verdict |
| Valeur espérée | ★ **valeur + apport moyen des paliers restants jusqu'à +12**, par archétype : un palier monte une sub au hasard (ou en ajoute une, tirée parmi les stats absentes, sous 4 subs) et vaut un **roll moyen** (milieu de la fourchette 6★ ÷ roll max, ~0,8 roll pour une stat utile en %). Sous +12, la pire sub hors archétype, **jamais la SPD**, est **supposée gemmée** (valeur basse légendaire ; elle perd sa valeur et ses montées espérées), signalé par un avertissement ; aucune meule. **Pas calculée** sous 3 subs et sous +9 : la rune sort de la grille. Sert à classer runes finies et à monter ensemble, par archétype et par slot (décidé le 2026-12-11) | potentiel max (chaque palier = 1 roll utile, gonfle les runes à monter) ; roll max par palier |
| Runes antiques | ★ **maximums normaux** : une antique peut dépasser 100 % de valeur ; ses gemmes et meules proposées sont antiques | maximums antiques |
| Runes rapides | ★ **les X runes les plus rapides de chaque slot ne sont jamais vendues** (SPD des subs et de l'innée, meule comprise, ex aequo compris ; X = 10, réglable (50 au départ, jugé trop large) : `--fast`, « keep top SPD » dans la GUI). Décidé le 2026-12-07 après une Vampire SPD 24 marquée à vendre | SPD ≥ 18 fixe ; rang protecteur ; SPD comptée double ; seuil plus bas |
| Runes équipées | ★ **« À remplacer »** avec le monstre qui la porte, au lieu de « Vendre » ; une rune verrouillée en jeu (`rune_lock_list`) n'est jamais à vendre | vendre comme les autres ; inventaire seul |
| Sortie | ★ **CLI + onglet GUI** : `swrayon coherence <export>` (tableau trié par verdict puis valeur) ; onglet « Runes » avec filtres verdict, slot, set, archétype, équipée, et le détail gemme et meules | CLI seule ; CLI + CSV |
| Meuler | ★ sur une rune gardée, une sub meulable **utile** à l'archétype, si une meule légendaire (antique pour une antique) ajoute **≥ ½ roll** ; triées par gain | toujours la meilleure meule |
| Sets de remplissage | ★ **pas de verdict automatique** : l'outil affiche la cohérence et le rang de la rune, l'utilisateur décide | seuil plus haut ; même seuil ; toujours vendre |

## Archétypes

Validés le 2026-12-07. Une stat de l'archétype compte ses rolls (valeur ÷ roll max) ; une stat
fixe compte en % du monstre de référence (15 000 PV, 1 000 ATK, 800 DEF) ; une stat hors archétype
0. Pour un archétype **lent**, la SPD compte **contre** la rune.

| Archétype | Stats utiles | Mains 2/4/6 | Contenu | Sets typiques |
|---|---|---|---|---|
| Nuker PvE | ATK%, CR, CD, SPD, ATK | ATK%, CR, CD, SPD, ATK | PvE | Rage, Fatal, Blade, Will |
| Nuker rapide | SPD, ATK%, CR, CD | SPD, ATK%, CR, CD | PvE, PvP | Violent, Swift, Rage, Will |
| Nuker lent | ATK%, CR, CD, ATK ; SPD contre | ATK%, CR, CD, ATK | PvP Leo | Rage, Fatal, Blade |
| Scaleur PV | PV%, CR, CD, SPD, PV | PV%, CR, CD, SPD, PV | PvE, PvP | Rage, Fatal, Blade, Violent |
| Scaleur DEF | DEF%, CR, CD, SPD, DEF | DEF%, CR, CD, SPD, DEF | PvE, PvP | Rage, Blade, Violent |
| Bruiser | PV%, DEF%, CR, CD, SPD | PV%, DEF%, SPD | PvP | Violent, Will, Vampire, Revenge |
| Tank rapide | SPD, PV%, DEF%, RES | SPD, PV%, DEF%, RES | PvP | Violent, Will, Endure, Nemesis, Swift |
| Tank lent | PV%, DEF%, RES, PV, DEF ; SPD contre | PV%, DEF%, RES, PV, DEF | PvP Leo | Endure, Shield, Revenge |
| Contrôle | SPD, ACC, PV%, DEF% | SPD, ACC, PV%, DEF% | PvE, PvP | Violent, Despair, Focus, Swift, Will |
| Support | SPD, PV%, DEF%, RES | SPD, PV%, DEF%, RES | PvE, PvP | Swift, Violent, Will, Nemesis |

★ **La main décide de la famille** (2026-12-09, après une Violent slot 4 CD classée Bruiser parce
que PV% + DEF% battaient son ATK% 29) : une main CR/CD fait des dégâts, donc nukers et scaleurs
seulement ; le bruiser prend PV%, DEF% ou SPD en main. Toute main des slots 2/4/6 a au moins un
archétype.

Sets, selon l'utilisateur :

- **PvE** : Rage, Blade, Will, Fatal.
- **PvP** : Endure, Focus, Will, Violent, Nemesis, Revenge, Swift, Despair ; parfois Vampire,
  Shield.
- **Remplissage** : Energy, Guard, et par défaut Destroy, Seal, Fight, Determination, Enhance,
  Accuracy, Tolerance ; acceptés en set cassé si la rune est excellente.
- **Intangible** : complète n'importe quel set, donc compte pour tous les contenus.

## Questions ouvertes

Aucune.

## Sources

- [SW Forge](https://antajl.github.io/sw-forge/) — lu le 2026-12-07, sans date ni version.
- [Tomlora/SummonersWars_ScoringRunage_Dashboard](https://github.com/Tomlora/SummonersWars_ScoringRunage_Dashboard) — `fonctions/runes.py`, `SW python/grind_runes.py`.
- [sw-database, rune selling guide](https://www.sw-database.com/post/rune-selling-guide) — 2025-01-19.
- [BlueStacks, rune management endgame](https://www.bluestacks.com/blog/game-guides/summoners-war-sky-arena/sw-rune-management-guide-en.html) — 2021-03-02.
- [Wiki Fandom, Enchanted Gem](https://summonerswar.fandom.com/wiki/Enchanted_Gem) — table des gemmes collée par l'utilisateur le 2026-12-07 (le site refuse les accès automatiques).
- [Spokland, Grindstone](https://summonerswar.spokland.com/rune/grindstone) — lu le 2026-12-07, sans date.
- [gacha.gg, Summoners War mechanics](https://www.gacha.gg/summoners-war/mechanics) — lu le 2026-12-07, sans date ; maximums antiques, règles de meule et de gemme.
- Export `JSON_JESSJESS.json` du 2026-12-03.
