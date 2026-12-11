# GUI

[← README](../README.md)

Une interface native pour éditer `criteres.toml`, lancer le calcul et lire le résultat. Critères :
natif (pas de navigateur), rapide à écrire pour un outil à formulaires et tableaux, en Rust pur.

| Bibliothèque | Modèle | Pour | Contre |
|---|---|---|---|
| ★ egui / eframe (0.37) | mode immédiat, Rust pur | le plus rapide pour formulaires et tableaux ; accessibilité la plus mûre | rendu moins léché |
| Slint (1.18) | balisage déclaratif | joli, cible l'embarqué | un langage de balisage à apprendre |
| iced (0.14) | architecture Elm | propre | développement lent |
| GPUI | celui de Zed | performant | doc mince, champ texte manquant et plantages signalés |

## Décisions

- La GUI **édite le même `criteres.toml`** : charger, éditer, enregistrer, calculer, afficher. Le
  TOML reste la source de vérité et la CLI ne change pas.
- Les monstres se choisissent dans une **liste filtrée** des monstres du compte. En cas de doublon,
  l'exemplaire s'affiche avec niveau, étoiles et `unit_id`, et le choix remplit `unit_id`.
- Le **calcul** et la **mise à jour du bestiaire** tournent dans un thread, la fenêtre ne fige pas.
- Le code vit dans une crate `swrayon-gui` d'un **workspace** : la CLI ne compile pas egui.
- Le **résultat** : un panneau par monstre (stats, vitesse, ticks, score, efficacité, coût de
  retrait, tableau des 6 runes), puis les donneurs et le coût total. `resultat.json` est toujours
  écrit à côté du TOML.
- La GUI rouvre le **dernier export et le dernier TOML** (persistance d'eframe).
- **Disposition** : une barre du haut (export, TOML, mode, seuil, exclusions, Enregistrer,
  Calculer, Mettre à jour le bestiaire) et quatre onglets : Monstres (liste + éditeur), Équipes,
  Résultat, Combat (frise par vague, PV en barres, bascule export/build ; [fiche](simulateur-combat.md)).
- **Priorité** : l'ordre de la liste, réglé par ▲/▼ ; l'enregistrement renumérote de 1 à N.
- **Édition d'un monstre** : combinaisons de sets en listes déroulantes (+/−), main stats des
  slots 2/4/6 en cases à cocher, grille min / max / poids sur les 8 stats (vide = pas de
  contrainte), colonne « from runes », stat par stat (`from_runes = ["SPD"]` : min/max = apport des runes et
  sets, sans la base ni, pour SPD, le bonus du compte et le lead ; `SPD = 160` veut dire +160),
  case « Assume crit » (`assume_crit`), `ticks_max` facultatif.
- **Calculer** enregistre d'abord le TOML, puis calcule ; les erreurs s'affichent en rouge, avec
  le même message que la CLI.
- **Enregistrer réécrit le TOML** depuis les données : les commentaires sont perdus, les
  monstres sont triés par priorité et renumérotés de 1 à N. Accepté (pas de `toml_edit`).
- **Test** : un aller-retour TOML → état de la GUI → TOML qui redonne les mêmes critères. Le reste
  se vérifie en lançant l'appli.

## Sources

- [A 2026 Survey of Rust GUI Libraries](https://blog.wybxc.cc/blog/rust-gui-survey-2026/)
- [Rust GUI Frameworks in 2026: egui vs iced vs Slint](https://www.pistack.xyz/posts/2026-08-25-rust-gui-frameworks-egui-iced-slint-comparison/)
- [GPUI vs egui vs iced](https://gpui-starter.freeoxide.com/blog/gpui-vs-egui-vs-iced/)
