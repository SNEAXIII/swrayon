# EHP et dégâts

[← README](../README.md)

> Statut : **décidé** le 2026-11-26. Trois stats dérivées par monstre : dégâts moyens d'un skill
> (`DMG`), `EHP` et `EHP_D`. Chacune prend un minimum et un poids dans le score. La cible
> est déclarée par équipe.
>
> **Rouvert le 2026-12-12** ([artefacts et reliques](artefacts-reliques.md)) : défense
> `1000 / (1142 + 3,572 × DEF)` et montées de skill additives dans le crit, d'après swcalc, à
> valider sur un coup réel ; subs d'artefact et reliques comptés dans `DMG`. **Codé le 2026-12-13.**

Critère : un minimum de dégâts doit pouvoir écarter un build, y compris pour un skill qui ne tape
pas sur l'ATK : Luna S3 et Shamann S2 tapent sur les PV max de la cible, d'autres skills tapent sur
les PV, la DEF ou la SPD du monstre.

## Dégâts

| Option | Ce qu'elle mesure | Luna, Shamann, skills PV/DEF/SPD |
|---|---|---|
| SWOP option 1, « standard formula » | `ATK × (1 + crit)`, sans skill | faux : seule l'ATK compte |
| ★ Dégâts d'un skill choisi | formule SWARFARM du skill, montées de skill au niveau max, crit | justes |

★ Dégâts d'un skill = `formule(stats) × crit × DMG% × défense`, où le crit est un seul terme additif `1 + CD + Σ « Damage +x % » des montées` (swcalc), et où :

- **formule** : `multiplier_formula_raw` de SWARFARM, déjà structurée. Par exemple Luna S3 vaut
  `7,2 × ATK + 0,15 × PV max de la cible`, et Shamann S2 `3,5 × ATK + 0,18 × PV max de la cible`.
- **montées** : toujours comptées au niveau max du skill. Le niveau actuel, lu dans l'export (champ `skills`), n'est qu'affiché (`lv 5/7`) ;
  sous la forme `[id com2us, niveau]`. Les bonus par niveau sont dans `upgrades` sur SWARFARM.
- **variables** : celles du monstre (ATK, `ATTACK_TOT_HP`, DEF, `ATTACK_SPEED`) viennent de la
  recherche. Celles de la cible (`TARGET_TOT_HP`, `TARGET_DEF`, `TARGET_SPEED`) viennent de la
  cible de l'équipe.
- **crit** : hors donjon, la moyenne `1 + CR × CD`, CR de fiche plafonné à 100 % (ni lead ni
  avantage d'élément) ; les montées de skill s'ajoutent à `CD` (additives, et non plus multiplicatives).
  Dans une équipe de donjon, un coup est critique seulement si CR de fiche + lead + avantage
  d'élément contre cette cible ≥ 100, ou avec `assume_crit` ; sinon il ne l'est pas. `assume_crit = true` dans le `[[monster]]` : toujours critique, × (1 + CD) ; pour un crit
  garanti, ajoute alors un minimum séparé de CR ≥ 100.
- **séquence** : pour un monstre qui a des tours dans les `[[team.wave]]` de son équipe, `DMG` est
  la **somme de ses tours**, chacun contre sa vraie cible (un skill `aoe` contre tous les ennemis de
  la vague), cibles à PV pleins ; sans tour, le `skill` du `[[monster]]`. Les passifs ne comptent
  pas ([dette](dette-technique.md)). Le lanceur est à PV pleins, ou à `low_hp` % avec `hp = "low"`.
- **défense de la cible** : × `1000 / (1142 + 3,572 × DEF cible)`, la formule du jeu d'après swcalc (ex-`1140 + 3,5`).

## Règles retenues

| Sujet | Choix |
|---|---|
| Critères du monstre | ★ un skill (1, 2 ou 3) pour `DMG` ; `DMG`, `EHP` et `EHP_D` prennent `min` et `poids`, comme les 8 stats de fiche |
| Choix du skill | ★ par défaut, le skill du slot le plus haut qui a une formule de dégâts gérée (Luna S3 ; Shamann S2, son S3 est passif). `skill = 2` dans le `[[monstre]]` pour un autre. Dans la GUI, une liste des skills du monstre avec leur formule, passifs grisés, et les montées lues dans l'export |
| Données | ★ tous les monstres : `bestiaire` télécharge aussi `/api/v2/skills/` (5 418 skills) ; chaque monstre de `/api/v2/monsters/` liste ses skills |
| Cible | ★ par équipe : PV et DEF du boss ou de l'ennemi visé. DEF absente = 800, comme SWOP. PV absents = 0, avec un avertissement si le skill tape sur les PV de la cible |
| Monstre hors équipe | cible par défaut : DEF 800, PV 0 |
| Stats utilisées | ★ `DMG` : stats de combat (fiche + tours + compétence de guilde + lead de l'équipe), comme pour la vitesse. `EHP` et `EHP_D` : stats de combat aussi, tours, guilde et lead compris (par défaut ; `ehp_combat = false`, case « Combat EHP » décochée : la fiche, comme SWOP, environ 27 % de moins). Les min/max des 8 stats de fiche restent sans bonus ni lead |
| Sets d'équipe | ★ par set **imposé** par les `sets` d'un membre (la combinaison qui en a le moins), à chaque membre de l'équipe : Fight +8 % de l'ATK de base, Determination +8 % de la DEF, Enhance +8 % des PV ; l'équipe courante seulement, même en raid. Un set d'équipe porté sans être demandé n'est pas compté par l'optimiseur ; le simulateur de combat compte, lui, les sets **portés** (runes en place ou du build). Accuracy et Tolerance (ACC, RES) sont ignorés |
| Buff ATK | ★ option d'équipe `atk_buff` (case « ATK buff ») : +50 % de l'**ATK totale** de combat (runes, tours et lead compris : ATK × 1,5), d'après deux fils du forum Com2uS de 2015, sans source officielle. Compté dans `DMG` et donc dans le partage ATK/CD de son poids |
| Tours | ★ **lues dans l'export** (`deco_list`, depuis le 2026-12-16) : Crystal Altar (PV), Ancient Sword (ATK), Guardstone (DEF), 1 % de la base par niveau ; Sanctuaire de l'élément du monstre (ATK), 1 % par niveau et 21 % au niveau 20 ; Fallen Ancient Guardian (CD), de 1 à 25 points. Niveau max 20 (l'ancien max du niveau 10). Un export sans `deco_list` les prend au max (PV, ATK, DEF +20 %, élément +21 %, CD +25). La SPD garde `bonus_vitesse` (Sky Tribe Totem non lu) |
| Compétences de guilde | ★ toujours PV/ATK/DEF +5 %, quel que soit le contenu : chaque contenu (Cairos, raid, Labyrinthe, Rift) a la sienne, et toutes valent +5 % |
| SPD des formules | ★ vitesse de combat (`ATTACK_SPEED`) : bonus du compte et lead compris |
| Crit | ★ moyenne selon le CR ; `assume_crit` : coup critique uniquement |
| E.HP | ★ formule du jeu, avec et sans défense cassée |

## Dans le score

`DMG`, `EHP` et `EHP_D` se comptent en rolls, comme les stats de fiche (voir [score](score.md)) :
**1 roll = +8 % de leur valeur sans runes** (base), comme 1 roll de PV% ou d'ATK%.

`score = Σ poids(stat) × rolls(stat)`, sur les 8 stats de fiche et les 3 stats dérivées. Un roll
de PV% seul donne donc environ 1 roll d'E.HP. Avec `poids EHP = 1`, une rune PV% sur un monstre
riche en DEF vaut plus qu'une rune DEF% sur un monstre sans PV : c'est la synergie que les poids
séparés de PV et de DEF ne voient pas.

**Exception, le poids `DMG`** : il devient des poids de fiche sur `ATK`, `PV`, `DEF`, `SPD` et
`CD`, chacun selon ce qu'un roll de la stat ajoute au `DMG` du build actuel, contre la cible de
l'équipe ; la stat la plus utile prend le poids `DMG` entier. Le CR de ce build est monté au
minimum de `cap_crit` : en donjon, un coup ne crite qu'au cap, et un monstre nu, loin du cap,
donnerait sinon un poids nul au CD. Un skill sur l'ATK seule pondère
ATK et CD presque pareil ; un skill sur les PV max de la cible (Luna, Shamann contre un géant)
pondère surtout `CD`, sans oublier sa part d'ATK. C'est linéaire, donc aussi rapide que des
poids écrits ; le score ne suit plus le produit ATK × CD loin du build actuel. Le **minimum**
`DMG` reste exact, et le rapport affiche `DMG` dès qu'il y a un skill.

## Recherche

Tous les coefficients sont positifs sur les stats du monstre, et les soustractions ne portent
que sur la cible. Les trois stats dérivées croissent donc avec chaque stat.

- **Minimum** : la stat dérivée calculée sur le max atteignable de chaque stat la majore. Si même
  cette valeur reste sous le minimum, on coupe la branche, sans nouvelle structure.
- **Poids** : le score n'est plus une somme rune par rune. La borne du score devient : la part
  additive, plus la stat dérivée calculée sur les max atteignables. Elle reste juste, mais elle
  est plus lâche, parce que le max de PV et le max de DEF ne vont pas ensemble. On coupe donc
  moins de branches. À mesurer sur GB12 ; si c'est trop lent, il faudra resserrer la borne.

Couverture : 4 051 skills SWARFARM ont une formule, et 3 930 (97 %) n'utilisent que les
variables ci-dessus. Les autres (PV courants, nombre d'alliés, dés…) sont signalés comme non
gérés.

## E.HP

| Version | E.HP | E.HP D (défense cassée) |
|---|---|---|
| SWOP 2016 (`optimize.php`) | `PV × (1000 + 3 × DEF) / 1000` | `PV × (1000 + 1,5 × DEF) / 1000` |
| ★ Formule du jeu | `PV × (1142 + 3,572 × DEF) / 1000` | même formule, DEF × 0,3 (Défense cassée −70 %) |

La formule du jeu vient de la réduction des dégâts, `1000 / (1142 + 3,572 × DEF)` : l'E.HP vaut
donc les PV divisés par la part des dégâts que le monstre encaisse.

## Fiabilité

Non vérifiée contre le jeu : c'est un ordre de grandeur, fiable pour classer les builds d'un même
monstre, pas pour prédire le chiffre affiché.

| Élément | Source | Confiance |
|---|---|---|
| Formules des skills | SWARFARM, données de la communauté | bonne ; un rééquilibrage récent peut manquer |
| Montées de skill | SWARFARM, niveau max | bonne |
| Crit × (1 + CD) | mécanique connue | bonne |
| Défense `1000 / (1142 + 3,572 × DEF)` | swcalc (relevés en jeu à ~0,1 %) | moyenne |
| Coups multiples | `hits` de SWARFARM : 1 à 8 coups, mais 102 skills à 0 (donnée manquante) | moyenne : total = formule × coups, 1 coup si 0 |
| Tours lues dans l'export, SPD de combat | table des bâtiments de jaswa (`account-buildings.ts`, d'après le wiki Fandom, RuneManager et SWARFARM), vérifiée en jeu le 2026-12-16 sur Julie (Thousand Shots laisse un Medium Crystal de Punisher B10 à quelques PV, comme le simulateur) | SPD à vérifier |

Vérification prévue : comparer à l'option 2 de SWOP (dégâts par skill) sur 2 ou 3 monstres, avec
les mêmes réglages (DEF ennemie 800, montées max, crit).

## Mesure (2026-11-27)

`criteres-teshar-astar` : les 8 nukers passent de `ATK` + `CD` à `DMG = 3`, et les équipes
prennent leur donjon (GB12, Necro B12).

| Variante | Temps |
|---|---|
| Poids de fiche (original) | 6,2 s |
| Poids de fiche + donjons | 6,8 s |
| Poids `DMG` en terme dérivé (avant) | plus de 2 min, malgré une borne tangente (PC sur batterie) |
| Poids `DMG` en poids de fiche (actuel) | 7,9 s |

PC branché, sauf mention : sur batterie, tout est environ 5 fois plus lent. Le terme dérivé
coupait trop peu (candidats triés sur CR/SPD seuls) : le poids `DMG` passe en poids de fiche.

## Caveats

- La part liée aux PV max de la cible ne dépend pas des runes. Elle ne change pas le classement
  des builds, seulement l'atteinte du seuil. Contre un boss à gros PV (géant), elle domine la
  valeur sans runes : 1 roll de `DMG` (+8 %) y demande donc beaucoup d'ATK, et le poids `DMG`
  pèse moins face aux autres poids. C'est fidèle au combat, mais à savoir en réglant les poids.
- 96 skills tapent sur les PV max de la cible. Aucune limite générale contre les boss n'a été
  trouvée. 2 skills annoncent une réduction contre les boss (« 10 % for bosses ») dans leur seul
  texte, hors formule : elle n'est pas comptée.
- Ne sont pas comptés : l'élément, les buffs et debuffs, ni les subs d'artefact
  de dégâts (« dégâts du S3 + x % », « dégâts supplémentaires de x % des PV »). SWOP les ajoute
  depuis sa v7.8.
- `ATTACK_SPEED` : on prend la vitesse de combat ; à vérifier en jeu sur un skill SPD.
- Tours : valeurs max des anciens bâtiments de gloire (Ancient Sword, Guardstone, Sanctuary of
  Energy, Fairy Tree, tours d'élément), devenus compétences d'invocateur au patch 8.1.4. Elles
  ne sont pas lues dans `wizard_skill_list` (seul l'id 14, la SPD, y est identifié) et n'ont pas
  été revérifiées en jeu depuis 8.1.4.
- Compétence de guilde : +5 %, comme le menu « Guild skills » de SWOP, appliqué comme les tours.
- SWOP 2016 multipliait son « DPS » par la vitesse rapportée à la vitesse de base. Son auteur
  prévenait que ce chiffre ne permettait pas de comparer deux monstres.

## Sources

- [SWARFARM `/api/v2/skills/`](https://swarfarm.com/api/v2/skills/?format=api) :
  `multiplier_formula_raw`, `upgrades`, `scales_with`. 5 418 skills, lus le 2026-11-26.
- [cvbarros/swoptimizer](https://github.com/cvbarros/swoptimizer) : `optimize.php`,
  `calculateAtkDps` et `calculateEffectiveHp`, le code du SWOP web de 2016.
- [Equations, Summoners War Sky Arena Wiki](https://summonerswar.fandom.com/wiki/Equations) :
  `f_def = 1000 / (1140 + 3,5 × DEF)`, remplacée par celle de swcalc (1142 ; 3,572) le 2026-12-13.
- [Mise à jour 8.1.4, MuMu Player](https://www.mumuplayer.com/blog/summoners-war-8.1.4-update.html) :
  les bâtiments de gloire et les drapeaux deviennent des compétences d'invocateur.
- [sw-forge, `monsters-stats-calc.js`](https://github.com/antajl/sw-forge) : `wizard_skill_list`,
  `skill_id` 14 = totem de vitesse ; les autres id n'y sont pas.
- [SWOP](https://tool.swop.one/) : seules les étiquettes « E.HP », « E.HP D » et « Option 1 »
  y figurent, sans formule. Le changelog complet (changelog.swop.one) est illisible, son
  certificat a expiré.
