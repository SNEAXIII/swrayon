# swrayon

Optimiseur qui affecte automatiquement les runes et artefacts d'un compte Summoners War à un
groupe de monstres, selon des critères et une priorité par monstre.

## Language

**Monstre**:
Une unité du compte, lue dans l'export, que l'outil peut équiper.
_Avoid_: champion, unit, mob

**Export**:
Le fichier JSON produit par SW Exporter (SWEX) : monstres, runes, artefacts, bonus du compte.
_Avoid_: dump, save

**Build**:
Les 6 runes et 2 artefacts affectés à un monstre par l'outil.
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

**Exclusion**:
Un monstre dont l'outil ne touche ni ne prend les runes et artefacts.
_Avoid_: lock, verrou

**Vitesse de combat**:
La vitesse de base plus les runes, le lead et les tours ; c'est sur elle que portent le speed tune
et les tickrates.
_Avoid_: speed, SPD affichée

**Speed tune**:
Une contrainte d'ordre de vitesse de combat entre deux monstres d'une équipe (« A ≥ B + 3 »).
