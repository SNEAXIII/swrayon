# Donjons

[← README](../README.md)

> Statut : **décidé** le 2026-11-26.

Critère : ne plus taper à la main les vitesses ennemies (`ennemis`) ni la cible des dégâts. Une
équipe nomme son donjon, et swrayon en tire :

- la vitesse du trash le plus rapide, du mini-boss et du boss, pour la simulation des tours ;
- les PV et la DEF du boss, pour la cible des dégâts ([fiche](ehp-degats.md)) ;
- la RES du boss, pour afficher qui est capé en précision.

## Règles retenues

| Sujet | Choix |
|---|---|
| Choix du donjon | ★ `donjon = "Giant's Keep B12"` dans `[[equipe]]`, liste déroulante dans la GUI. Il remplit `ennemis` et la cible des dégâts. Un `ennemis` ou une `cible` écrits à la main l'emportent |
| Données | ★ figées dans `assets/dungeons.json`, versionné et compilé dans le programme : le plus haut étage de chaque donjon de fin de jeu, tiré de SWARFARM (GB, DB, Necro B12 ; Steel Fortress, Punisher's Crypt, Spiritual Realm B10 ; les quatre Abyss B2), régénérés par `swrayon dungeons` (`/api/v2/dungeons/`, `/api/v2/levels/`), plus les étages que SWARFARM n'a pas, écrits à la main : **Rift Raid R5** : boss à 832 185 PV, 2 670 DEF, 192 SPD, RES 30, neutre (Pure). En `raid`, aucun ennemi n'est simulé (pas de cut) ; `after_boss = true` garde l'équipe sous la vitesse du boss |
| Vitesses simulées | ★ trash le plus rapide, mini-boss et boss : 169, 164 et 90 pour GB12 |
| Cible des dégâts | ★ PV et DEF du boss |
| Précision | ★ option `cap_acc` du monstre : `min ACC = RES max des ennemis − 15`, sur toutes les vagues ([fiche](cap-accu-crit.md)). Remplace le phénotype `debuffeur`. Le rapport et l'onglet Résultat affichent « capé » ou « manque X % » |

## Précision capée

La résistance effective vaut `max(RES de l'ennemi − ACC du monstre, 15 %)`. Elle ne descend pas sous
15 %, donc toute ACC au-delà de `RES − 15` ne sert à rien : à ce point, le monstre est **capé**.

## Étages du haut, d'après SWARFARM

| Donjon | Trash le plus rapide | Mini-boss (SPD) | Boss | SPD | PV | DEF | RES | ACC capée |
|---|---|---|---|---|---|---|---|---|
| Giant's Keep B12 | 169 | Kuhn 164 | Ancient Giant | 90 | 238 620 | 2 208 | 69 % | 54 % |
| Dragon's Lair B12 | 169 | Zaiross 163 | Legendary Dragon | 163 | 265 545 | 3 605 | 80 % | 65 % |
| Necropolis B12 | 169 | Grego 164 | Ancient Lich King | 109 | 189 615 | 1 449 | 69 % | 54 % |
| Steel Fortress B10 | 145 | — | Ancient Tormentor | 150 | 182 040 | 2 529 | 39 % | 24 % |
| Punisher's Crypt B10 | 170 | — | Ancient Punisher | 175 | 181 950 | 2 338 | 39 % | 24 % |
| Spiritual Realm B10 | 169 | Moria 164 | Ancient Spirit | 150 | 219 000 | 1 980 | 15 % | 0 % |
| Giant's Keep Abyss B2 | 169 | Kuhn 164 | Abyssal Ancient Giant | 90 | 359 850 | 1 870 | 50 % | 35 % |
| Dragon's Lair Abyss B2 | 169 | Zaiross 163 | Abyssal Legendary Dragon | 163 | 318 810 | 2 776 | 80 % | 65 % |
| Necropolis Abyss B2 | 169 | Grego 164 | Abyssal Ancient Lich King | 109 | 172 920 | 1 328 | 50 % | 35 % |
| Halls B10 (gardiens) | 86 à 117 | — | Keeper of … | 114 | 61 080 à 277 650 | 694 à 5 871 | 35 à 75 % | 20 à 60 % |

Chaque étage, et pas seulement le dernier, a ses vagues dans l'API : 899 niveaux en tout.

## Caveats

- La dernière vague contient aussi des entités « Tower (Pure) » : 526 305 PV à GB12, et plus
  rapides que le boss sur certains étages. Je les prends pour des parties du boss ou des cristaux.
  Elles sont exclues du boss et de la vitesse, sans vérification en jeu.
- Les données SWARFARM peuvent dater. Steel Fortress Abyss n'a aucune vague. Les Halls donnent
  114 de SPD pour tous les gardiens et des PV/DEF disparates. GB12, DB12 et Necro B12 collent à
  tes `ennemis` actuels (169 puis 90 pour GB12).
- Mini-boss repéré à l'œil : un ennemi d'une vague intermédiaire avec au moins 2,5 fois les PV
  médians du trash. Steel et Punisher n'en ont pas de net.

## Sources

- [SWARFARM `/api/v2/dungeons/`](https://swarfarm.com/api/v2/dungeons/?format=api) : 361 donjons.
- [SWARFARM `/api/v2/levels/`](https://swarfarm.com/api/v2/levels/?format=api) : 899 niveaux.
  Par vague et par ennemi : `hp`, `attack`, `defense`, `speed`, `resist`, `accuracy_bonus`.
  Lu le 2026-11-26.
