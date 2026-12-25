# Artefacts et reliques dans les calculs

[← README](../README.md)

> Statut : **codé** le 2026-12-13 (branche `feat/artefacts-reliques`), décidé le 2026-12-12. Tout
> a été fait **en une fois** : optimiseur, `DMG`, presets, formule swcalc, simulateur et
> contrainte de kill. Il reste les points à vérifier en jeu (plus bas) et la
> [dette](dette-technique.md). Plan : [`docs/plans/2026-12-12-artefacts-reliques.md`](plans/2026-12-12-artefacts-reliques.md).

Objectif : optimiser les artefacts avec les runes, compter les reliques, et faire entrer leurs
effets dans les stats, les stats dérivées (`DMG`, `EHP`, `EHP_D`) et les séquences de vague du
simulateur, pour que les seuils de one-shot collent au jeu.

## Décidé

### Optimisation

| Sujet | Choix |
|---|---|
| Artefacts | ★ **optimisés** comme les runes : la recherche choisit les 2 artefacts de chaque monstre. La [piste](piste-artefacts.md) écartée en V1 est reprise ([ADR 0001](adr/0001-artefacts-dans-la-recherche.md)) |
| Build | ★ 6 runes + 2 artefacts + 1 relique. Provenance, donneurs et coût de retrait couvrent les artefacts |
| Pool | ★ les 830 artefacts du compte, équipés et libres, aux mêmes règles que les runes : un monstre exclu garde ses artefacts, `garder` et `negliger` aussi |
| Contenu | ★ les effets d'artefacts et de reliques jouent pareil dans tous les modes, RTA comprise ; seul le gain de barre par tick change en RTA (1,5 %, voir [tours](tours.md)), donc seul le speed tune est touché |
| Slots | ★ slot 1 = artefact de l'élément du monstre ; slot 2 = artefact de son archétype SWARFARM, ajouté au cache `bestiary`. Les artefacts **intangibles** (`unit_style` 98 = intangible d'archétype, 6 sur le compte, vérifié en jeu le 2026-12-12 ; intangible d'élément, aucun sur le compte) sont **ignorés pour l'instant** ([dette](dette-technique.md)) ; plus tard : à tous, un seul par monstre. Artefacts réservés aux monstres 6★ |
| Score | ★ un effet compte s'il se traduit en stat déjà utilisée : main fixe → fiche (minimums de fiche compris) ; CD du skill choisi, dégâts en plus, dégâts infligés à l'élément de la cible → `DMG`. Les autres effets (vol de vie, soin, précision…) ne comptent qu'avec un **poids nommé** dans le TOML, en rolls d'artefact (1 = roll max SWARFARM) |
| Recherche | ★ les 2 artefacts entrent dans la même recherche que les runes, comme deux slots de plus. Avant la recherche, on ne garde par monstre que les artefacts non dominés sur les effets qui comptent pour lui. Sans SPD ni CR, ils ne touchent pas au speed tune |
| Coût de retrait | ★ par rang, **vérifié en jeu** le 2026-12-12 : commun 300, magique 2 000, rare 5 000, héros 15 000, légendaire 30 000 mana. Calculé sur le rang actuel (`rank`) : les 830 artefacts du compte sont au rang 5 (tous à +15), soit 30 000 chacun, preset compris. Leur rareté d'origine (`natural_rank`, celle que le jeu affiche) varie : 122 Legend, 488 Hero, 175 Rare, 18 Magic, 27 Normal ; on ne sait pas si le coût suit l'une ou l'autre ([dette](dette-technique.md)) |
| Presets | ★ une rune ou un artefact ne sert qu'une fois **dans une équipe**, mais plusieurs équipes peuvent le partager ([ADR 0002](adr/0002-runes-exclusives-par-equipe.md)). Option d'équipe `preset = true` par défaut ; `false` pour un contenu sans preset |
| Hors équipe | ★ les monstres d'aucune équipe gardent la règle actuelle : équipement physique, une rune sur un seul monstre, donneurs et coût de retrait |
| Équipe en preset | ★ le rapport montre la provenance (« taken from Bravo ») et le coût de retrait comme hors équipe : prendre une rune portée par un autre monstre coûte, preset compris (vérifié en jeu le 2026-12-13). Une pièce partagée par deux équipes compte une fois dans le total et les donneurs (2026-12-13, remplace « ni donneurs ni coût ») |
| Monstre dans deux équipes | ★ un build par équipe (Teshar en GB12 et en Necro peut différer) |
| Priorité | ★ les équipes en preset s'optimisent chacune seule, en parallèle ; la priorité départage les monstres d'une même équipe, et les monstres hors équipe entre eux |
| RTA | ★ pas de contenu `rta` pour l'instant : noté en [dette technique](dette-technique.md) |
| Reliques | ★ choisies aussi : pour chaque monstre, la meilleure des reliques du compte. Une relique s'applique à 100 monstres à la fois (note des développeurs) : son choix ne prive personne et ne coûte rien à la recherche |

### Calculs

| Sujet | Choix |
|---|---|
| `DMG` | ★ CD du skill choisi (400–403, 410), CD de première attaque sur le 1er coup de chaque cible (411), CD sur cible unique à ton tour (224), CD selon les PV de l'ennemi (222, 223) aux PV de `target_hp` pour tous les coups (pleins par défaut : 222 au max, 223 à zéro ; `low` : `low_hp` %), dégâts infligés à l'élément de la cible (300–304), dégâts en plus (218–221) |
| `EHP`, `EHP_D` | ★ sans les réductions d'artefact (CD reçus, dégâts reçus d'un élément) : ni élément ni crit ennemi dans l'EHP |
| Relique, propriété unique | ★ `floor(stat / X) × b` ; pente `b / X` pour le poids `DMG`, déjà linéarisé |
| Relique, bonus de dégâts | ★ Conquest entre dans le terme additif DMG% (`1 + élément + attaque à plusieurs + relique + autres`), comme les bonus « dégâts infligés » de swcalc ; il ne touche donc pas les dégâts en plus. Resolute entre dans les réductions additives, avec celles des artefacts. Aucune source ne le dit (swcalc ne parle pas des reliques, gacha.gg donne l'effet sans le terme ; Gemini et Grok sans source, 2026-12-12). Écart avec un multiplicateur à part : 1 à 1,5 % (élément 15–25 %, Conquest 8 %). L'additif donne toujours moins : c'est le choix prudent, cohérent avec le pire scénario de la contrainte de kill ([dette](dette-technique.md)) |
| Relique, stat lue | ★ stat de combat sans buffs (fiche + tours + guilde + lead), lue au début du combat. gacha.gg : « counted at the start of battle », « not affected by Monster skills » |
| Relique, main | ★ ATK, DEF ou PV en % de la base, ajouté aux % des runes, et compté dans la fiche. **Vérifié en jeu** le 2026-12-12 : Teshar affiche 3 854 d'ATK, soit 1 098 + 2 479 (runes) + 200 (artefacts) + 7 % × 1 098 ; avec un % du total, ce serait 4 041 |
| Formule des dégâts | ★ alignée sur swcalc : défense `1000 / (1142 + 3,572 × DEF)`, montées de skill **additives** dans le crit (`1 + CD + montées`), DMG% en un seul terme additif, dégâts en plus hors crit, défense et DMG%. Environ −15 % sur `DMG` pour un nuker à 200 % de CD : à valider sur un coup réel avant de toucher aux seuils |

### Simulateur et séquences

| Sujet | Choix |
|---|---|
| Effets joués | ★ rouvre « hors V1 » de la [fiche du simulateur](simulateur-combat.md). Entrent : les effets de `DMG` ci-dessus, la CD de première attaque (411 : l'AoE du S3 de Teshar sur les cibles secondaires), l'effet du buff ATK (204, 226), les CD reçus et les dégâts reçus d'un élément sur les coups ennemis, les reliques Conquest et Resolute. Restent dehors : le buff SPD (206), les PV perdus, le vol de vie, la résurrection, les soins |
| PV de la cible | ★ ceux de la simulation : pleins au premier coup, puis les barres baissent. Ils servent aux skills sur les PV restants de la cible (38 skills) et aux CD 222 et 223 |
| PV du lanceur | ★ un **sélecteur PV pleins / PV bas** avant chaque skill de la séquence ; « bas » = 30 %, réglable. Il sert aux skills sur les PV restants du lanceur (19 skills) |
| Optimiseur | ★ lanceur et cible à PV pleins, sauf `hp = "low"` dans le `[[monster]]` |

### Décidé à l'interview du 2026-12-12

| Sujet | Choix |
|---|---|
| Formule | ★ celle de swcalc **partout** : optimiseur, `DMG`, simulateur ([EHP et dégâts](ehp-degats.md)) |
| Crit en donjon | ★ un coup est critique seulement si CR de fiche + lead + avantage d'élément contre cette cible ≥ 100, ou avec `assume_crit` ; sinon il ne l'est pas. Hors donjon : la moyenne `1 + CR × CD` |
| `DMG` | ★ somme des tours du monstre dans les séquences de son équipe, chacun contre sa vraie cible, à PV pleins ; sans tour, le `skill` comme avant |
| Contrainte de kill | ★ une équipe dont tous les membres ont un build est simulée au **pire scénario** ; elle échoue si l'étage n'est pas nettoyé à la fin de la séquence ou si un allié meurt (vague `one_shot = false`). Le rapport dit « Floor not cleared » |
| `no_kill` | ★ suffixe d'un tour dont le skill ne doit pas tuer sa cible (garder le passif de Teshar) : s'il la tue, la vague échoue |
| PV du lanceur | ★ `hp = "low"` dans le `[[monster]]` pour `DMG`, suffixe ` low` / ` full` sur un tour du simulateur ; « bas » = `low_hp` de l'équipe, 30 % par défaut. Le simulateur relit les PV avant chaque coup |
| Propositions | ★ `proposals = n` : jusqu'à n builds d'artefacts proposés au rapport, qui libèrent des artefacts disputés ; non simulés ([dette](dette-technique.md)) |
| Presets | ★ une option par équipe : `preset = true` par défaut, un build par (monstre, équipe) ; rune ou artefact partagé entre équipes en preset, exclusif dans une équipe |
| Intangibles | ★ ignorés : lus, jamais proposés |
| Conquest | ★ additif dans le DMG% (choix prudent : donne toujours moins qu'un multiplicateur à part) |
| Skills | ★ le simulateur joue chaque skill allié au **niveau max**, dégâts et cooldown, avec un avertissement quand l'export est en dessous (badge dans la GUI, ligne dans `swrayon combat`, `skills_not_max` au rapport). Les ennemis gardent leur niveau |

### Ordre de la recherche

Codé dans cet ordre : les 6 runes (les plus étroites d'abord), **puis** l'artefact d'élément,
l'artefact d'archétype et la relique. C'est un écart avec l'[ADR 0001](adr/0001-artefacts-dans-la-recherche.md)
(artefacts comme deux slots de plus, donc en tête) : après les runes, ils ne coûtent qu'aux
feuilles. Le choix d'une seule recherche tient (amendement de l'ADR).

### Temps mesurés

Release, 24 threads, `cargo opt` :

| Fichier | Avant (`origin/main`) | Après |
|---|---|---|
| `criteria-gb12teshar-nb12astar.toml` | 27,5 à 28,5 s | 20 à 21 s |
| `criteria-gb12teshar.toml` | 1,0 s | 1,5 s (la borne de la contrainte de kill, une recherche par stat et par membre) |

`nb12astar` gagne à l'ordre des niveaux et aux presets (deux équipes en parallèle) ; `gb12teshar`
paie la contrainte de kill, qui rejette les 90 premiers builds de Teshar (sans elle, les meilleurs
builds ratent la vague 1 : le passif *Tempest* n'est pas dans `DMG`).

## Où on en est

- **Code** : tout est codé (module `gear`, `damage`, `search`, `assign`, `combat`). Les artefacts
  étaient ignorés depuis le commit `26a413e` (2026-12-03) ; ils sont lus, choisis et exclusifs
  par équipe.
- **Simulateur** ([fiche](simulateur-combat.md)) : joue l'équipement, les coups un par un, le
  sélecteur de PV, `no_kill` et les skills au max. Il partage la formule de `damage.rs`.
- **À faire une fois** : relancer `cargo bestiary`, pour que le cache garde l'archétype de chaque
  monstre (sans lui, aucun artefact de slot 2 n'est proposé).
- **Pas encore vérifié en jeu** : la formule swcalc sur un coup réel avant de toucher aux seuils
  de one-shot, et Valiant, Timeless et Primal en % de la base ([dette](dette-technique.md)).

## Ce que contient l'export (relevé le 2026-12-11)

| Clé | Contenu |
|---|---|
| `unit_list[].artifacts[]` | 121 artefacts équipés : `type` (1 élément, 2 archétype), `attribute`, `unit_style`, `rank` (rang actuel, 5 dès +12), `natural_rank` (rareté d'origine, affichée en jeu : un Rare à +15 a `rank` 5, `natural_rank` 3, vérifié le 2026-12-13), `level`, `pri_effect` `[id, valeur, …]`, `sec_effects` `[[id, valeur, montées, …], …]` |
| `artifacts[]` | 709 artefacts libres |
| `unit_list[].relics[]` | la relique gravée sur le monstre : 3 monstres sur 133 (Teshar, Astar, Baleygr) |
| `relics[]` | 10 reliques : `type` (1 à 16), `upgrade_curr`, `durability`, `pri_effect` `[id, %]`, `sec_effect` `[type, seuil X, % par X]` |

## Artefacts : effets

Table des id d'après SWEX (`app/mapping.js`). Main stat : 100 PV, 101 ATK, 102 DEF, en valeur fixe.

| Famille | Id | Effets |
|---|---|---|
| Dégâts du skill | 400–403, 410, 411 | CD +x % sur S1, S2, S3, S4, S3/S4, première attaque |
| Crit conditionnel | 222, 223, 224 | CD jusqu'à +x % selon les PV de l'ennemi (hauts, bas) ; CD des skills à cible unique à ton tour |
| Dégâts additionnels | 218–221 | dégâts en plus égaux à x % des PV, de l'ATK, de la DEF, de la SPD |
| Élément | 300–304, 305–309 | dégâts infligés à un élément +x % ; dégâts reçus d'un élément −x % |
| Défense | 213, 214 | dégâts reçus sous contrôle −x % ; CD reçus −x % |
| Buffs | 204–207, 226 | effet des buffs ATK, DEF, SPD, CR, ATK/DEF +x % |
| PV perdus | 200–202 | ATK, DEF, SPD en hausse selon les PV perdus |
| Autres | 203, 208–212, 215–217, 225, 404–409 | contre-attaque, attaque à plusieurs, bombe, renvoi, écrasement, vol de vie, résurrection, soin et précision par skill |

## Artefacts : règles et valeurs

- **Slots** : 2 par monstre. Slot 1 (`type` 1) : artefact d'élément, de l'élément du monstre
  (63 sur 63 dans l'export). Slot 2 (`type` 2) : artefact d'archétype (`unit_style` 1 attaque,
  2 défense, 3 PV, 4 support), de l'archétype du monstre ; le cache `bestiary.json` ne garde
  l'archétype SWARFARM qu'après un `cargo bestiary` récent.
- **Pool** : les 830 artefacts du compte (121 équipés, 709 libres) sont tous légendaires, +15,
  avec 4 subs : aucune projection à faire.
- **Main à +15** (SWARFARM) : PV +1 500, ATK +100, DEF +100, en valeur fixe.
- **Subs** : 4 subs, et 4 montées réparties aux paliers +3, +6, +9, +12 ; une montée ajoute un
  roll de la même plage. `sec_effects` = `[id, valeur, montées reçues, conversions, …]`.

Plage d'un roll (SWARFARM, `bestiary/models/artifacts.py`) :

| Effet | Roll | Effet | Roll |
|---|---|---|---|
| CD S1, S2, S3/S4, première attaque | 4–6 % | Dégâts en plus, % des PV | 0,2–0,3 % |
| CD cible unique à ton tour (224) | 2–4 % | Dégâts en plus, % de l'ATK, de la DEF | 2–4 % |
| CD selon PV ennemi hauts (222) | 4–6 % | Dégâts en plus, % de la SPD | 25–40 % |
| CD selon PV ennemi bas (223) | 8–12 % | Dégâts infligés à un élément | 3–5 % |
| Effet du buff ATK/DEF (226) | 3–5 % | Dégâts reçus d'un élément | 4–6 % |
| Effet du buff SPD (206) | 4–6 % | CD reçus | 2–4 % |
| Vol de vie | 5–8 % | Bombe, contre-attaque et attaque à plusieurs | 2–4 % |

Retirés au patch 8.0.0 mais encore portés par de vieux artefacts : ATK/DEF/SPD selon les PV
perdus (200–202, 9–14 %), PV et barre à la résurrection (216, 217), CD S3 et S4 séparés (402, 403).

Efficacité SWARFARM d'un artefact : `Σ valeur / roll max ÷ 8`.

## Multiplicateurs des skills

Les formules SWARFARM (`multiplier_formula_raw`) sont déjà évaluées par `skills.rs`. Sur 5 416
skills :

| Variable | Skills | Exemple | Géré |
|---|---|---|---|
| ATK | la plupart | `ATK × 4,1 + 0,1 × PV max cible` (Element Explosion) | ✓ |
| `ATTACK_TOT_HP` (PV max du lanceur) | 410 | `PV × 1,0` (Shadow Defense) | ✓ |
| `ATTACK_SPEED` | 159 | `ATK × (SPD + 140) / 50` (Ambush) | ✓ |
| `TARGET_TOT_HP` | 96 | Luna S3, Shamann S2 | ✓ |
| `TARGET_CUR_HP_RATE` (PV restants de la cible) | 38 | `ATK × (8,8 − 3,3 × PV %)` (Chow Down) | ✗ |
| `ATTACK_CUR_HP_RATE` (PV restants du lanceur) | 19 | `ATK × (3,5 × PV % + 4)` (Crushing Armor) | ✗ |
| `TARGET_SPEED` | 5 | `(SPD + 80) / SPD cible × 1,8 × ATK` (Silver Light) | ✓ |
| `ATTACK_LOSS_HP`, `ATTACK_WIZARD_LIFE_RATE`, `LIFE_SHARE` | 8 | PV perdus, PV du compte, partage | ✗ |

Les buffs (swcalc) : ATK ×1,5, DEF ×1,7, SPD ×1,3, sur la stat totale. Un artefact « effet du
buff +x % » les renforce, avec une puissance tronquée : 50 % × 1,11 = 55,5, compté 55 %.

## Artefacts : formules (swcalc.cz, modèle communautaire)

`Dégâts = (Multiplicateurs × Crit × DMG% × Défense × Variance + Additionnels) × Réductions`

- **Crit** : un seul terme additif ; la CD du monstre, les CD d'artefact (par skill, première
  attaque, cible unique à ton tour, PV de l'ennemi) et les **montées de skill** s'y additionnent ;
  les CD reçus s'en retranchent.
- **DMG%** : `1 + élément (artefact) + attaque à plusieurs (artefact) + autres` (passifs, buffs).
- **Défense** : `1000 / (1142 + 3,572 × DEF)`.
- **Additionnels** (218–221) : `stat × x %`, après la variance ; ni crit, ni défense, ni DMG%.
- **Réductions** : artefact + passifs − marque, additifs entre eux, puis les réductions
  multiplicatives une à une.

## Artefacts : augmentations et réductions (Ellia's Wiki)

Chaque effet selon le terme de la formule qu'il touche. « Max » = 5 rolls max sur le même effet.

| Effet | Roll / max | Calcul | Exemple |
|---|---|---|---|
| CD d'un skill (S1–S4, S3/S4), première attaque | 4–6 % / 30 % | additif à la CD | 200 % de CD + 10 % → 210 % |
| CD cible unique à ton tour (224) | 2–4 % / 20 % | additif à la CD | ne marche pas pour un skill multi-cible qui ne touche qu'un ennemi (Baleygr) |
| CD selon PV ennemi hauts (222) | 4–6 % / 30 % | additif à la CD | plein effet contre un ennemi à 100 % de PV |
| CD selon PV ennemi bas (223) | 8–12 % / 60 % | additif à la CD | plein effet contre un ennemi à 0 % de PV |
| Dégâts infligés à un élément | 3–5 % / 25 % | multiplie les dégâts du skill, **pas** les dégâts en plus | 10 000 → 11 000 |
| Dégâts en plus, % PV / ATK / DEF / SPD | 0,2–0,3 % / 1,5 % ; 2–4 % / 20 % ; 20–40 % / 200 % | fixes, **par coup**, sur la stat totale ; ni DEF, ni crit, ni élément ; la marque les augmente | 1 000 ATK et 10 % → +100 par coup |
| Contre-attaque, attaque à plusieurs, bombe | 2–4 % / 20 % | multiplie les dégâts | 10 000 → 11 000 |
| Dégâts reçus d'un élément | 4–6 % / 30 % | multiplie les dégâts reçus | 10 000 → 9 000 |
| CD reçus | 2–4 % / 20 % | retranché de la CD de l'attaquant | ennemi à 200 % → 190 % |
| Effet du buff ATK / DEF / SPD | 3–5 % ; 2–4 % ; 4–6 % / 25 %, 20 %, 30 % | multiplie la valeur du buff, additif avec le passif de Miriam | buff ATK 50 % → 55 % |
| ATK / DEF / SPD selon les PV perdus (ancien) | 8–12 % / 60 % | % de la stat de base, proportionnel aux PV perdus | 10 % à 50 % de PV → +5 % de la base |
| Vol de vie | 5–8 % / 40 % | multiplie le vol de vie (Vampire compris) | 50 % → 55 % |

Arrondis : les effets d'artefact sont arrondis à l'entier inférieur, les dégâts en plus aussi,
stat par stat.

Formule d'Ellia (page « en construction ») :
`[(1 + élément) × D + dégâts en plus] × (1 + Σ amplis)`, avec `D = Σ stat × multiplicateur × crit ×
défense × variance` et `crit = 1 + montées + CD artefact − CD reçus + CD`. La marque, Darion et les
autres amplis s'additionnent entre eux et touchent aussi les dégâts en plus.

Écarts avec swcalc, qu'on garde pour la formule (relevés en jeu à ~0,1 %) :

| Point | swcalc | Ellia |
|---|---|---|
| Défense | `1000 / (1142 + 3,572 × DEF)` | `1000 / (1140 + 3,5 × DEF)` |
| Élément et passifs « dégâts infligés » | un seul terme additif | élément à part ; passifs et marque dans les amplis |

Les deux s'accordent sur : montées additives dans le crit, dégâts en plus hors crit, DEF et élément.

## Reliques (ajoutées le 2026-04-14)

Une relique a une **main** (ATK, DEF ou PV %, de 3 % à +0 à 20 % à +15) et une **propriété
unique** : « +b % de quelque chose par tranche de X d'une stat », X lu au début du combat et
réduit aux paliers +3, +6, +9, +12, +15.

| Famille | Effet | Stats lues | b |
|---|---|---|---|
| Conquest | dégâts infligés | ATK, DEF, PV | 1 % |
| Resolute | dégâts reçus (−) | ATK, DEF, PV | 1 % |
| Valiant | ATK | SPD, DEF, PV | 2 % |
| Timeless | DEF | ATK, SPD, PV | 2 % |
| Primal | PV max | ATK, SPD, DEF | 2 % |
| Restore | soins et boucliers | PV | 2 % |

Seuil X à +0 / +3 / +6 / +9 / +12 / +15 : ATK et DEF 2 500 / 2 000 / 1 500 / 1 000 / 750 / 500 ;
PV 45 000 / 36 000 / 27 000 / 18 000 / 13 500 / 9 000 ; SPD 300 / 250 / 200 / 150 / 125 / 100.

Les 16 `type` de l'export collent à 6 familles × stats lues (3 + 3 + 3 + 3 + 3 + 1). Ordre
déduit des 10 reliques du compte (seuils et % concordent), non confirmé pour les types absents :

| `type` | 1 | 2 | 3 | 4–6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Relique | Conquest ATK ✓ | Conquest DEF ✓ | Conquest PV | Resolute ATK/DEF/PV | Valiant SPD | Valiant DEF ✓ | Valiant PV ✓ | Timeless ATK | Timeless SPD | Timeless PV ✓ | Primal ATK | Primal SPD ✓ | Primal DEF | Restore ✓ |

Exemple : Teshar porte une Conquest ATK +3 (`[1, 2000, 1]`) : +1 % de dégâts par tranche de
2 000 ATK, et ATK +7 %.

## À vérifier en jeu

| Point | Comment | Ce qui en dépend |
|---|---|---|
| Tranche entière | facultatif : la description de la relique de Teshar affiche-t-elle une valeur active ? Écart sous 0,1 % de dégâts | rien de bloquant |
| Montées additives dans le crit | facultatif : le wiki Fandom donne déjà `stat × multiplicateur × (100 % + montées + CD)`, comme swcalc (relevé le 2026-12-12) | rien : décidé |

## Inconnues

- Relique : plafond ; ordre des `type` 3–7, 10, 11, 13, 15 ; nombre max de monstres par relique
  (100 d'après la note officielle d'avril, 150 d'après gacha.gg et SWLens : sans effet ici).
- Artefacts : courbe des CD selon les PV de l'ennemi (222, 223) entre les deux bouts donnés par
  Ellia, supposée linéaire ; code de l'intangible d'élément dans l'export (aucun sur le compte).
- Skills à plusieurs coups : PV de la cible (CD 222/223, formules sur les PV restants) relus avant
  chaque coup ou une fois au lancement ; crit tiré par coup ou par skill. Le simulateur relit avant
  chaque coup. swcalc dit seulement que la CD 222/223 « applies to all hits ».
- Relique Conquest et élément : terme additif ou multiplicateur à part (voir plus haut).
- Recoupement par Gemini et Grok le 2026-12-12, sources vérifiées ensuite : rien de neuf hormis la
  variance (ci-dessous). Les points ci-dessus restent sans source.

Variance (swcalc) : triangulaire, ±2,8 % pour les dégâts sur une stat, ±2,35 % pour les dégâts
directs sur les PV max ; appliquée avant les dégâts en plus. Le simulateur joue tes coups à la
variance moyenne et compte son écart (±2,8 % partout, un peu plus large que vrai pour les skills
sur les PV) ; voir les [aléas du combat](aleas-combat.md).

## Presets de deck (sortis le 2026-04-30)

Un preset enregistre un deck par contenu, avec les runes et les artefacts de chaque monstre. Les
mêmes runes et artefacts peuvent servir dans plusieurs presets à la fois, et un preset garde les
siens même si le monstre change ensuite d'équipement : « vous pourrez continuer à utiliser en
combat les runes et artéfacts enregistrés dans le preset ». De 3 à 25 slots selon le contenu.

Mettre sur un monstre une rune portée par un autre coûte son retrait, preset compris
(**vérifié en jeu** le 2026-12-13) ; la news Steam disait le contraire (« enregistrer et utiliser
un preset ne coûte pas de mana », vue dans un résumé de recherche, non datée). Un preset reprend
la relique gravée sur le monstre au moment présent (même source). Artefacts
et reliques ne servent pas dans la Dimension Arena (note du 2026-11-04).

Contenus (note du 2026-04-08, avant la sortie) : Cairos (Temple du chaos, donjons), Rift,
Passage des dimensions, Subjugation ; en défense : Arène, Arène interserveur, Combats
d'occupation (qui perdent leur ancienne gestion de runes séparée). Non dits : raids, RTA, reliques
dans les presets, coût en mana au chargement.

## Ce qui existe déjà

- [SWLens, Arena Builder](https://www.swlens.io/guides/arena-builder) : un optimiseur qui donne à 4
  monstres d'arène leurs meilleures runes, artefacts et relique en un calcul. Pas de speed tune
  d'équipe ni de donjon.

## Sources

- [SWEX `app/mapping.js`](https://github.com/Xzandro/sw-exporter/blob/master/app/mapping.js) :
  id des effets d'artefacts, types, rangs ; rien sur les reliques. Lu le 2026-12-11.
- [swcalc.cz, Game mechanics](https://swcalc.cz/game-mechanics) : formule des dégâts par termes,
  « modèle, pas code du jeu », écart annoncé ~0,1 % sur leurs relevés. Lu le 2026-12-11.
- [gacha.gg, mechanics](https://www.gacha.gg/summoners-war/mechanics) : reliques (familles,
  seuils, main, durabilité, coûts) et plages des subs d'artefacts. Lu le 2026-12-11.
- [RPG Gamers, 2026-04-14](https://rpggamers.com/news/relics-are-now-available-in-summoners-war) :
  sortie des reliques, main et propriété unique, durabilité.
- SWARFARM API v2 : aucun point d'accès pour les artefacts ni les reliques (relevé le 2026-12-11).
- [SWARFARM `bestiary/models/artifacts.py`](https://github.com/PeteAndersen/swarfarm/blob/1390e53b85e8abbadaffe9809e6450ebb865e970/bestiary/models/artifacts.py),
  version du 2023-12-04, retirée du dépôt le 2024-12-04 : main à chaque niveau, plage d'un roll
  par effet, efficacité, effets retirés aux patchs 6.2.0 et 8.0.0.
- `data/skills.json` (cache SWARFARM) : variables des formules, relevé le 2026-12-11.
- [Note des développeurs du 12e anniversaire](https://www.summonerswar.com/fr/skyarena/news/list/6514),
  2026-04-08 : presets de deck, relique « appliquée simultanément à un maximum de 100 monstres ».
- [Guide:Skill damage, wiki Fandom](https://summonerswar.fandom.com/wiki/Guide:Skill_damage) :
  montées de skill additives avec la CD, vu dans un résumé de recherche le 2026-12-12 (page
  payante à la lecture directe).
- [News Steam de Summoners War](https://steamcommunity.com/app/2426960/allnews/) : presets sans
  mana (résumé de recherche), artefacts et reliques absents de la Dimension Arena (2026-11-04).
- [Steel Fortress Abyss](https://summonerswarskyarena.info/steel-fortress-abyss/) et
  [v8.1.9](https://summonerswar.spokland.com/game/update/v8.1.9_update_notice-2023-12-29) : artefacts
  intangibles, tous archétypes ou tous éléments, un seul par monstre, sans conversion.
- [Ellia's Wiki, Artifacts](https://elliabot.neocities.org/game_mechanics/artifacts/) et
  [Damage calculations](https://elliabot.neocities.org/game_mechanics/damage_calculations/) : calcul
  de chaque effet d'artefact, exemples, arrondis, formule « en construction ». Lu le 2026-12-12.
- [Inven Global, 2026-04-29](https://www.invenglobal.com/articles/21467/com2us-launches-deck-preset-update-to-celebrate-12th-anniversary-of-summoners-war)
  et [RPG Gamers, 2026-04-30](https://rpggamers.com/news/deck-preset-now-available-in-summoners-war) :
  sortie des presets, même équipement dans plusieurs presets, 3 à 25 slots.
