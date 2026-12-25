# Simulateur de combat (« check damage »)

[← README](../README.md)

> Statut : **livré le 2026-12-10** ; équipement, coups un par un, sélecteur de PV, `no_kill` et
> skills au max ajoutés le 2026-12-13 ([artefacts et reliques](artefacts-reliques.md)). Les décisions du 2026-12-09 ci-dessous restent la référence.
> Deux entrées : la CLI `cargo combat <toml> [--team <nom>] [--build] [--export <fichier>]` et l'onglet
> « Combat » de la GUI (`cargo gui`). Exemple complet : [`data/criteria-gb12teshar.toml`](../data/criteria-gb12teshar.toml).

### Pas géré

- passifs de boss (seuls *Tempest* de Teshar et un repli à la main existent), passifs ennemis ;
- soins, boucliers, contrôles (stun, gel, sommeil), retraits de barre d'attaque (`Decrease ATB`) ;
- Restore (soins de relique), buff SPD d'artefact (206), PV perdus, vol de vie, résurrection ([fiche](artefacts-reliques.md)) ;
- skills ennemis au niveau 1 (SWARFARM ne donne pas leur niveau) ;
- notes SWARFARM hors liste blanche : l'effet est signalé, pas appliqué ;
- tirage de variance coup par coup : tes coups sont à la moyenne et leur écart compté à part ; les chances d'effet, la RES et la variance sont dans l'[arbre des aléas](aleas-combat.md), pas dans le déroulé principal (voir [dette technique](dette-technique.md)) ;
- passif *Reverser* de l'Ancient Punisher (Punisher's Crypt) : formule inconnue, voir la [dette technique](dette-technique.md).

Objectif : pour une équipe et un donjon, dérouler chaque vague tour par tour, sans rien saisir
à la main : qui joue, quel skill, sur quelle cible, avec quels buffs et debuffs, et combien de
dégâts. Puis dire si chaque vague tombe et, sinon, combien il manque. Exemple GB12 : Prilea casse la
DEF, Teshar tape (S1/S2) et son passif S3 enchaîne, Teon boost Teshar et lui donne le buff ATK,
puis Teshar rejoue avec ce buff.

Inspiration : un calculateur de dégâts mono-monstre (stats saisies, preset d'ennemi par vague,
buffs cochés à la main, gradients). On reprend l'idée du preset de vague et des dégâts par
cible. On ne reprend pas la saisie manuelle des stats et des buffs : ici, les stats viennent de
l'export et les buffs des skills joués.

## Décidé

| Sujet | Choix |
|---|---|
| Forme | ★ un onglet de la GUI egui (`cargo gui`), sur les modules existants : `turns.rs` (ticks, cuts, boosts), `skills.rs` (formules SWARFARM), `assets/dungeons.json` (vagues) |
| Stats | ★ celles de l'export, ou celles du build proposé par l'optimiseur (bascule). Pas de saisie manuelle. Tours du compte lues dans l'export ; sets d'équipe (Fight, Determination, Enhance) comptés d'après les runes **portées** par l'équipe, pas d'après les sets imposés |
| Verdict | ★ vague par vague : ordre des tours, skill joué, dégâts par cible, ennemis restants ; « vague nettoyée au tour N » ou « il manque X dégâts sur tel ennemi » |
| Skills joués | ★ la séquence nomme le skill (`Prilea S3 -> Kuhn`) ou le laisse à la **liste de priorités** du monstre (`Teshar -> Kuhn`) : le premier skill disponible dont la condition passe. Les passifs (Teshar S3) se déclenchent seuls. L'ordre réel vient du moteur de ticks ; si la séquence attend un autre monstre, la vague passe en rouge (« ordre différent ») |
| Vagues | ★ seule une vague avec une **séquence** (qui joue quoi, sur qui) est calculée. Son objectif est que le boss ou le mini-boss meure, ce qui valide la salle ; sans boss ni mini-boss, tous les ennemis. `one_shot = true` par défaut : l'objectif doit tomber avant le premier tour ennemi. Sur la vague du boss, `one_shot = false` : les ennemis jouent et tapent, et la vague échoue si un allié meurt ou si la séquence finit avant le boss. Une vague sans séquence n'est pas calculée (grisée) ; la suivante part avec tous les skills prêts, avec un avertissement |
| Pire cas | ★ ce qui fait le plus de dégâts contre toi : les coups des ennemis au haut de la variance. Tes coups sont à la variance moyenne, leur écart est compté par l'arbre des aléas |
| Cible des ennemis | ★ un **encaisseur** déclaré par équipe : chaque coup ennemi à cible unique va sur lui, les AoE touchent toute l'équipe |
| Affichage | ★ une **frise par vague** : une carte par tour (icône, skill, cible), les effets en pastilles, les PV des alliés et des ennemis en barres après chaque tour. Les vagues qui passent sont pliées (verdict) et se déplient ; le run **s'arrête à la première vague ratée**, dépliée jusqu'à l'échec, car les skills et les cooldowns des vagues suivantes en dépendent |
| Effets joués | ★ les buffs et debuffs simples et prévisibles, des deux côtés : DEF↓, ATK↑, ignore DEF, marque, hausse de barre d'attaque. Ils viennent des effets SWARFARM, et une petite table codée à la main couvre les passifs (Teshar *Tempest*, Luna « si PV pleins »). Un effet inconnu est signalé sur la carte, jamais ignoré en silence. Les **notes** SWARFARM d'un effet suivent une liste blanche, au pire cas : position du coup, « Guaranteed… », « After attacking » s'appliquent ; « If at full HP » et « Elemental Advantage » (contre la cible) s'évaluent ; toute autre note signale l'effet et ne l'applique pas. Les debuffs d'un skill se posent à la fin du skill, comme au dernier coup |
| Chances | ★ dans le déroulé principal, tes effets passent à 100 %, sans RES ni chance. L'[arbre des aléas](aleas-combat.md) tire tes debuffs (chance × résistance) et les alliés des attaques groupées |
| Hors V1 | boucliers, soins, retraits de barre d'attaque, contrôles (stun, gel, sommeil : ignorés des deux côtés), buff SPD d'artefact, PV perdus, vol de vie, résurrection |
| Équipement | ★ **entré le 2026-12-13** ([fiche](artefacts-reliques.md)) : effets d'artefact (CD par skill, 411 sur le premier coup de chaque cible, 224 hors AoE, 222 et 223 selon les PV de la cible, dégâts en plus par coup, élément, CD reçus), effet du buff ATK (204, 226), reliques Conquest (DMG%) et Resolute (réductions des coups ennemis) |
| Coup par coup | ★ chaque coup d'un skill allié évalue la formule avec **les PV du moment** de la cible et du lanceur, et s'arrondit seul : un coup sur cible morte est perdu. Un coup ennemi garde tous ses coups ensemble |
| PV du lanceur | ★ sélecteur par tour, ` low` (PV à `low_hp` % de l'équipe, 30 par défaut) ou ` full`, pour les coups de ce tour seulement ; ses PV simulés ne changent pas. Sans suffixe : ses PV réels |
| `no_kill` | ★ suffixe ` no_kill` d'un tour (combinable avec ` low` / ` full`) : si son skill tue sa cible (en AoE : un ennemi de la vague), la vague échoue (« Prilea killed Golem 1 too early ») |
| Attaques groupées | ★ **codé le 2026-12-13** (`combat/coop.rs`) : un skill avec l'effet `Ally Attack` fait jouer leur S1 à des alliés sur la même cible, après ses coups et ses effets (le DEF↓ posé leur profite), chacun avec ses stats, ses artefacts (effets de S1) et ses passifs (DEF↓ de Shaina). La note dit qui : « 1 Boomerang Warrior », « 1 Chakram Dancer » (famille = `master_id / 100`), « Up to 3 based on defense » (Team Up d'Icaru, n'importe quel allié). Suffixe ` with Talia, Shaina` pour les choisir et simuler le pire cas (dans l'onglet Combat : le menu « with » de la ligne de tour, affiché quand le skill a une attaque groupée) ; sans lui, le premier allié possible dans l'ordre des membres, un seul. Pas de chaîne : l'attaque d'un allié n'en déclenche pas d'autre |
| Talia S3 | ★ « Increase Damage » lu selon sa note : +50 % sur ses coups contre une cible à 50 % de PV ou moins (PV lus avant chaque coup), +50 % aux alliés qui attaquent avec elle |
| Sabrina S3 *Female Warrior* | ★ +20 % de dégâts sur un ennemi sans effet bénéfique, pour elle et les Chakram Dancers alliés tant qu'elle vit ; −20 % de dégâts qu'elle reçoit d'un ennemi qui a un effet bénéfique (ATK↑) |
| Niveau des skills | ★ chaque skill allié se joue au **niveau max**, dégâts et cooldown. Un skill sous le max dans l'export est signalé : badge « S3 lv 3/4 — simulated at max » dans la frise, ligne d'alerte dans `swrayon combat`, `skills_not_max` au rapport. Les ennemis gardent leur niveau |
| Contrainte de kill | ★ l'optimiseur simule ce moteur au pire scénario sur les équipes dont tous les membres ont un build, et rejette celles qui ne nettoient pas l'étage ([piste faite](piste-simu-optimiseur.md)) |
| Vitesse | ★ pas d'option à part : le simulateur réutilise le moteur de ticks du speed tune (`turns.rs`), **vague par vague**, face aux vrais ennemis de la vague. Toute l'équipe doit avoir joué, boosts compris, avant le premier tour ennemi ; sinon le cut s'affiche en rouge sur la frise, à son tour. L'optimiseur garde sa référence à l'échelle du donjon (169 / 164 / 90 en GB12), plus stricte. Deux alliés à **barre égale** : joue celui que la séquence attend, avec un avertissement de placement (« place Icaru left of Sabrina »), vague par vague ([dette](dette-technique.md)) |
| Entre vagues | ★ PV, cooldowns et buffs restants passent à la vague suivante ; **changer de salle avance chaque cooldown d'un tour** (passif compris) ; la barre d'attaque repart de 0 |
| Périmètre V1 | ★ un moteur générique pour tous les donjons de `dungeons.json`, validé d'abord sur la team GB12 Teshar (Prilea, Teshar, Teon ou Konamiya, Luna, Homunculus) |
| Dégâts manquants | ★ un échec dit ce qui manque : « il manque 4 210 dégâts sur Kuhn ». Pas de conversion en rolls ni en stats : sans les artefacts, elle serait fausse. Le lien avec l'optimiseur reste une [piste](piste-simu-optimiseur.md) |
| Ennemis | ★ ils jouent **et** tapent. SWARFARM `/api/v2/levels/` donne pour chaque ennemi son monstre (donc ses skills), son ATK, sa DEF, sa SPD et sa RES |
| Crit | ★ coup par coup, contre la cible réelle : CR de fiche + lead CR + élément contre **cette** cible (+15 avantage, −15 désavantage, Pure neutre) ; une AoE calcule chaque cible à part. Sous 100 % : pas de crit, et l'alerte « crit pas capé : 88 % contre Golem 2 ». En désavantage, le coup est en plus écrasé (−30 %). Les ennemis critiquent toujours |
| Variance | ★ tes coups à la variance **moyenne** (×1) depuis le 2026-12-16, ceux des ennemis au pire cas (×1,028). Chaque vague affiche la marge de chaque ennemi de l'objectif et l'écart type de la variance (« Small Crystal 1 +508 ±84 ») ; l'[arbre des aléas](aleas-combat.md) en tire la probabilité de rater. Le pire cas fixe ×0,972 faisait rater des vagues qui ne ratent jamais en jeu |

## Côté code (2026-12-10)

- **Moteur** : un module `src/combat/`, pur et testé, avec sa propre boucle de ticks aux mêmes règles
  que `turns.rs`, qui reste intact pour l'optimiseur. Un test vérifie que les deux donnent le même ordre
  quand aucun effet ne joue.
- **Données** : `Skill` gagne `effects`, `cooltime` et `aoe` (`serde(default)` : un vieux cache
  se lit encore, et l'onglet dit alors « relance cargo bestiary ») ; `Enemy` gagne `atk`, `crit_bonus`
  et ses skills (ids com2us), et `assets/dungeons.json` est régénéré.
- **Stats** : celles de combat, comme pour `DMG` (tours, guilde, lead, sets Fight, Determination et Enhance).
- **Onglet GUI « Combat »** : choix de l'équipe, bascule export/build.
- **TOML** :

```toml
[[team]]
tank = "Luna"                                       # l'encaisseur
script.Prilea = ["S3 if !def_break", "S2", "S1"]   # liste de priorités

[[team.wave]]
wave = 2
turns = ["Prilea S3 -> Kuhn", "Teshar -> Kuhn", "Teon S2 -> Teshar", "Teshar S1 -> Golem 2"]

[[team.wave]]
wave = 4
one_shot = false
turns = ["..."]
```

Suffixes d'un tour : `Teshar S2 -> Kuhn low no_kill`, `Sabrina S1 -> Kuhn with Shaina low`. Voir le
[README](../README.md).

Une cible ennemie se nomme par son nom, numérotée de gauche à droite en cas de doublon (`Golem 2`).

## Ce qui existe déjà

- **Tours** : simulation des ticks à 7 %, cuts et full boosts déclarés (`boosts = ["Teon -> Teshar"]`),
  voir [tours](tours.md).
- **Dégâts** : formule SWARFARM d'un skill, montées au max, formule de swcalc (défense, montées
  additives dans le crit), DEF de la cible, buff ATK en option d'équipe, voir
  [EHP et dégâts](ehp-degats.md).
- **Ennemis** : PV, DEF, SPD, RES et élément de chaque ennemi, vague par vague, pour 11 donjons.
- **Manque** : le cache `data/skills.json` ne garde ni les effets, ni le cooldown, ni la portée
  (AoE ou cible unique). L'API SWARFARM les donne pourtant de façon structurée :

| Monstre | Skill | Effets SWARFARM |
|---|---|---|
| Prilea | S2, S3 | `Decrease DEF`, 2 tours, cible unique (S1 : 45 %) |
| Teshar | S3 *Tempest*, passif | une attaque AoE en plus après une attaque à son tour ; cooldown 4, remis à zéro si un ennemi meurt |
| Shaina | S3 *Precision*, passif (com2us 12612) | ★ codé le 2026-12-13 : DEF↓ 1 tour sur chaque ennemi touché, à chaque attaque (cible d'un skill mono-cible, tous les ennemis d'un AoE), posée à la fin du skill. Sa précision +25 % joue sur `cap_acc` ([fiche](cap-accu-crit.md)) |
| Teon, Konamiya | S2 *Resurge* | `Increase ATB` 100 % + `Increase ATK` 1 tour, un allié |
| Luna | S3 | `Decrease ATB` 50 % sur la cible ; `Increase ATB` 100 % sur elle-même, *si PV pleins* |

## Données à ajouter

- `data/skills.json` : garder `effects` (nom, chance, quantité, cible, AoE, note), `cooltime`
  et `aoe`, déjà présents dans l'API.
- `assets/dungeons.json` : garder l'ATK et le monstre SWARFARM de chaque ennemi (`/api/v2/levels/`),
  qui donnent ses skills.
- Le TOML de l'équipe : les listes de priorités, l'encaisseur et les séquences de vague.

## Variance des dégâts

D'après swcalc.cz (non officiel, tiré de relevés), la variance suit une loi **triangulaire** :
±2,8 % (de 0,972 à 1,028) pour les skills sur une stat, ±2,35 % (de 0,9765 à 1,0235) pour ceux
sur les PV max de la cible. Une DEF cassée ne semble pas la changer. Tes coups valent ×1 en moyenne,
avec un écart type de 2,8 % / √6 ≈ 1,14 % par coup ; ceux des ennemis ×1,028 (pire cas). Ces valeurs
restent à vérifier en jeu ; la vague 1 de Punisher B10 (2026-12-16) s'accorde avec elles.

## Sources

- [swcalc.cz, Game mechanics](https://swcalc.cz/game-mechanics) : variance triangulaire ±2,8 % / ±2,35 %, relevé le 2026-12-09
- [Guide:Skill damage, wiki fandom](https://summonerswar.fandom.com/wiki/Guide:Skill_damage) : structure de la formule

- [SWARFARM API v2](https://swarfarm.com/api/v2/), `/monsters/?com2us_id=` et `/skills/<id>/` (champs `effects`, `cooltime`, `aoe`, `passive`), relevé le 2026-12-09
