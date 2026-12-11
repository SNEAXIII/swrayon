# Simulateur de combat (« check damage »)

[← README](../README.md)

> Statut : **décidé** le 2026-12-09. Rien n'est codé ; la suite passe par `flow:feature`.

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
| Stats | ★ celles de l'export, ou celles du build proposé par l'optimiseur (bascule). Pas de saisie manuelle |
| Verdict | ★ vague par vague : ordre des tours, skill joué, dégâts par cible, ennemis restants ; « vague nettoyée au tour N » ou « il manque X dégâts sur tel ennemi » |
| Skills joués | ★ une **liste de priorités** par monstre dans le TOML de l'équipe : à chaque tour, il joue le premier skill disponible dont la condition passe. Exemple : `Prilea = ["S3 if !def_break", "S2", "S1"]`, `Teon = ["S2 -> Teshar", "S1"]`. Les passifs (Teshar S3) se déclenchent seuls |
| Vagues | ★ par défaut, les listes de priorités tournent et les AoE tapent tout le monde, jusqu'à ce que la vague tombe. Une vague peut recevoir une **séquence précise** (qui joue quoi, sur qui) ; elle doit alors tomber **en one-shot**, avant que les ennemis jouent, sinon elle passe en rouge |
| Pire cas | ★ ce qui fait le plus de dégâts contre toi : tes coups au bas de la variance, ceux des ennemis au haut |
| Cible des ennemis | ★ un **encaisseur** déclaré par équipe : chaque coup ennemi à cible unique va sur lui, les AoE touchent toute l'équipe |
| Affichage | ★ une **frise par vague** : une carte par tour (icône, skill, cible), les buffs et debuffs en pastilles, les PV des ennemis en barres qui baissent, le verdict de la vague en bas. Un clic sur une carte ouvre le détail du calcul |
| Effets joués | ★ les buffs et debuffs simples et prévisibles, des deux côtés : DEF↓, ATK↑, ignore DEF, marque, barre d'attaque ±. Ils viennent des effets SWARFARM, et une petite table codée à la main couvre les passifs (Teshar *Tempest*, Luna « si PV pleins »). Un effet inconnu est signalé sur la carte, jamais ignoré en silence |
| Chances | ★ tes effets passent à 100 %, sans RES ni chance |
| Hors V1 | boucliers, soins, contrôles (stun, gel, sommeil : ignorés des deux côtés). Les effets d'artefacts, les reliques et le sélecteur de PV du lanceur entrent depuis le 2026-12-12 ([fiche](artefacts-reliques.md)) |
| Vitesse | ★ pas d'option à part : le simulateur réutilise le moteur de ticks du speed tune (`turns.rs`), **vague par vague**, face aux vrais ennemis de la vague. Toute l'équipe doit avoir joué, boosts compris, avant le premier tour ennemi ; sinon le cut s'affiche en rouge sur la frise, à son tour. L'optimiseur garde sa référence à l'échelle du donjon (169 / 164 / 90 en GB12), plus stricte |
| Entre vagues | ★ PV, cooldowns et buffs restants passent à la vague suivante ; la barre d'attaque repart de 0 |
| Périmètre V1 | ★ un moteur générique pour tous les donjons de `dungeons.json`, validé d'abord sur la team GB12 Teshar (Prilea, Teshar, Teon ou Konamiya, Luna, Homunculus) |
| Lien avec l'optimiseur | ★ V1 : aucun. Le simulateur vérifie un build sans relancer la recherche. Plus tard : [piste](piste-simu-optimiseur.md) |
| Ennemis | ★ ils jouent **et** tapent. SWARFARM `/api/v2/levels/` donne pour chaque ennemi son monstre (donc ses skills), son ATK, sa DEF, sa SPD et sa RES |
| Crit | ★ forcé, chaque coup critique |
| Variance | ★ pire cas fixe : tes coups à ×0,972, ceux des ennemis à ×1,028 (voir plus bas, à vérifier en jeu). Pas de tirage aléatoire en V1 |

## Ce qui existe déjà

- **Tours** : simulation des ticks à 7 %, cuts et full boosts déclarés (`boosts = ["Teon -> Teshar"]`),
  voir [tours](tours.md).
- **Dégâts** : formule SWARFARM d'un skill, montées au max, crit moyen ou forcé, DEF de la cible,
  buff ATK en option d'équipe, voir [EHP et dégâts](ehp-degats.md).
- **Ennemis** : PV, DEF, SPD, RES et élément de chaque ennemi, vague par vague, pour 11 donjons.
- **Manque** : le cache `data/skills.json` ne garde ni les effets, ni le cooldown, ni la portée
  (AoE ou cible unique). L'API SWARFARM les donne pourtant de façon structurée :

| Monstre | Skill | Effets SWARFARM |
|---|---|---|
| Prilea | S2, S3 | `Decrease DEF`, 2 tours, cible unique (S1 : 45 %) |
| Teshar | S3 *Tempest*, passif | une attaque AoE en plus après une attaque à son tour ; cooldown 4, remis à zéro si un ennemi meurt |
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
sur les PV max de la cible. Une DEF cassée ne semble pas la changer. En pire cas, tes coups valent ×0,972 et
ceux des ennemis ×1,028. Ces valeurs restent à vérifier en jeu.

## Sources

- [swcalc.cz, Game mechanics](https://swcalc.cz/game-mechanics) : variance triangulaire ±2,8 % / ±2,35 %, relevé le 2026-12-09
- [Guide:Skill damage, wiki fandom](https://summonerswar.fandom.com/wiki/Guide:Skill_damage) : structure de la formule

- [SWARFARM API v2](https://swarfarm.com/api/v2/), `/monsters/?com2us_id=` et `/skills/<id>/` (champs `effects`, `cooltime`, `aoe`, `passive`), relevé le 2026-12-09
