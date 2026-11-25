# swrayon

Optimiseur qui affecte automatiquement les runes d'un compte Summoners War à un groupe de
monstres, selon des critères et une priorité par monstre.

## Language

**Monstre**:
Une unité du compte, lue dans l'export, que l'outil peut équiper.
_Avoid_: champion, unit, mob

**Export**:
Le fichier JSON produit par SW Exporter (SWEX) : monstres, runes, artefacts, bonus du compte.
_Avoid_: dump, save

**Build**:
Les 6 runes affectées à un monstre par l'outil. Les artefacts équipés comptent dans ses stats
mais n'en font pas partie.
_Avoid_: set (réservé aux sets de runes), équipement

**Critères**:
Ce qu'un monstre exige et préfère : minimums durs, sets imposés, stats principales imposées,
poids du score.
_Avoid_: focus, profil, config

**Priorité**:
Le rang d'un monstre dans le groupe : un monstre plus prioritaire se sert avant ou pèse plus lourd.

**Équipe**:
Les monstres qui combattent ensemble : ils partagent un lead et des contraintes de speed tune.
_Avoid_: team, compo

**Contenu**:
Le mode de jeu déclaré par une équipe (dungeon, arène, guilde, général) ; il décide quels leads
s'appliquent.
_Avoid_: mode, zone

**Exclusion**:
Un monstre dont l'outil ne touche ni ne prend les runes.
_Avoid_: lock, verrou

**Vitesse de combat**:
La vitesse de base plus les runes, les artefacts et le lead ; c'est sur elle que portent le speed tune et les tickrates.
_Avoid_: speed, SPD affichée

**Speed tune**:
Une contrainte d'ordre de vitesse de combat entre deux monstres d'une équipe (« A ≥ B + 3 »).

**Donneur**:
Un monstre hors du groupe dont au moins une rune a été prise pour un build.
_Avoid_: victime, source

**Coût de retrait**:
Le mana à payer pour retirer de leurs porteurs actuels les runes d'un build.

**Mode glouton**:
Répartition où chaque monstre, dans l'ordre strict des priorités, prend son meilleur build parmi les
runes restantes.

**Mode équilibré**:
Répartition qui part du mode glouton puis échange des runes entre monstres tant que la somme
pondérée par la priorité des scores relatifs augmente.

**Roll**:
L'unité de mesure d'une stat : sa valeur divisée par le roll max d'une substat de rune légendaire 6★.

**Score**:
La somme des rolls d'un build, pondérés par les critères du monstre ; une stat sans poids compte zéro.

**Efficacité**:
Le score d'un build divisé par le score maximum théorique sur les mêmes stats pondérées.

**Tickrate**:
Le nombre de ticks qu'il faut à un monstre pour remplir sa barre d'attaque, fonction de sa vitesse de
combat.
