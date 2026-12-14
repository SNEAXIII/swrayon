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
Les 6 runes, les 2 artefacts et la relique affectés à un monstre par l'outil.
_Avoid_: set (réservé aux sets de runes), équipement

**Artefact**:
Un objet à 2 slots par monstre (un d'élément, un d'archétype) : une main fixe PV, ATK ou DEF et
4 effets nommés (CD d'un skill, dégâts en plus, dégâts infligés à un élément…).
_Avoid_: arté, relique

**Relique**:
Un objet gravé sur un monstre : une main en % (ATK, DEF ou PV) et une propriété unique, un bonus
par tranche d'une stat lue au début du combat.
_Avoid_: artefact, gravure

**Dégâts en plus**:
Les dégâts d'artefact égaux à x % d'une stat du lanceur, ajoutés au coup sans crit, défense ni
bonus de dégâts.
_Avoid_: dégâts additionnels, fixed damage

**Critères**:
Ce qu'un monstre exige et préfère : minimums durs, sets imposés, stats principales imposées,
poids du score. Un monstre à optimiser a au moins un poids non nul.
_Avoid_: focus, profil, config

**Priorité**:
L'importance du runage d'un monstre : un monstre plus prioritaire se sert avant dans les runes ou
pèse plus lourd. Sans rapport avec l'ordre de jeu, qui ne dépend que des vitesses et des positions.
_Avoid_: ordre

**Phénotype**:
Un préréglage de rôle (nuker, swift nuker, trash, trash speed) qui fixe les main stats des slots
2, 4 et 6 et le runage d'un monstre.
_Avoid_: profil, preset, rôle

**Équipe**:
Les monstres qui combattent ensemble : ils partagent un lead et des contraintes de speed tune.
_Avoid_: team, compo

**Preset**:
Le deck enregistré d'une équipe pour un contenu, avec son propre équipement : ses runes et
artefacts peuvent servir aussi dans d'autres presets. Dans le TOML, `preset = true` (défaut) : un
build par (monstre, équipe), avec la provenance et le coût de retrait (prendre une rune portée par
un autre monstre coûte, preset compris) ; `false` : exclusif, comme hors équipe.
_Avoid_: deck, sauvegarde

**Contenu**:
Le mode de jeu déclaré par une équipe (dungeon, arène, guilde, général) ; il décide quels leads
s'appliquent.
_Avoid_: mode, zone

**Exclusion**:
Un monstre dont l'outil ne touche ni ne prend les runes.
_Avoid_: lock, verrou

**Vitesse de combat**:
`ceil(base × (1 + bonus du compte + lead + Swift) + runes)` ; c'est sur elle que portent le speed tune et les tickrates.
_Avoid_: speed, SPD affichée

**Speed tune**:
Une contrainte d'ordre de vitesse de combat entre deux monstres d'une équipe (« A ≥ B + 3 »).

**Donneur**:
Un monstre hors du groupe dont au moins une rune a été prise pour un build.
_Avoid_: victime, source

**Coût de retrait**:
Le mana à payer pour retirer de leurs porteurs actuels les runes d'un build.

**Runage**:
Ce que l'outil fait des runes d'un monstre : `optimiser` (le meilleur build, par priorité),
`garder` (ses runes en place, sans recherche) ou `negliger` (ses runes en place si elles passent
ses critères, sinon le build le plus modeste qui les passe, après les monstres à optimiser).

**Mode priorité**:
Répartition exacte où chaque monstre à optimiser, dans l'ordre des priorités, prend son meilleur
build parmi ceux qui laissent tous les suivants respecter leurs critères, leurs speed tunes et la
simulation de leur équipe, sans cut. `glouton` en est l'ancien nom.
_Avoid_: glouton

**Mode équilibré**:
Répartition qui part du mode priorité puis échange des runes entre monstres tant que la somme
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

**Cut**:
Un ennemi qui joue après le premier tour d'une équipe et avant que chacun de ses monstres ait joué
une fois.

**Full boost**:
Un skill qui remplit de 100 % la barre d'attaque d'un allié ou de toute l'équipe (Konamiya).

**Archétype**:
Le rôle qu'une rune peut servir, défini par une famille de stats (Nuker, Tank, Contrôle…), SPD utile
à tous. Propre à une rune, sans monstre : le rôle d'un monstre est son phénotype.
_Avoid_: rôle, build, phénotype

**Cohérence**:
La part des rolls d'une rune (main, innée, subs) qui servent son meilleur archétype.
_Avoid_: synergie, efficacité (réservée au score d'un build)

**Gemme**:
Un objet qui remplace une sub d'une rune +12 par une autre stat ; une seule sub gemmée par rune.
_Avoid_: enchant, meule (une meule ajoute à une sub existante)

**Simulateur de combat**:
L'onglet qui déroule un donjon vague par vague pour une équipe : qui joue, quel skill, sur qui,
avec quels effets et quels dégâts. Son verdict est le « check damage ».
_Avoid_: calculateur, simu de dégâts

**Liste de priorités**:
Les skills d'un monstre dans l'ordre de préférence, chacun avec sa condition. À son tour, il joue
le premier skill disponible dont la condition passe.
_Avoid_: rotation, script (sauf dans le TOML)

**Séquence de vague**:
L'ordre exact des tours d'une vague : qui joue quoi, sur qui. Une vague qui en a une doit tomber
en one-shot.
_Avoid_: combo

**Encaisseur**:
Le monstre d'une équipe qui reçoit tous les coups ennemis à cible unique dans la simulation.
_Avoid_: tank (rôle de jeu, pas forcément le même)

**PV bas**:
L'état du lanceur choisi avant un skill dans une séquence de vague : 30 % de ses PV par défaut,
contre « PV pleins ». Les PV de la cible viennent de la simulation, jamais du sélecteur.
_Avoid_: low HP, PV restants

**Proposition**:
Un autre build d'artefacts qu'un monstre peut prendre à la place de celui qui lui est affecté,
quand celui-ci pèse sur d'autres : le rapport en liste `proposals` (1 par défaut), chacune avec ce
qu'elle libère. Elle n'est pas simulée.
_Avoid_: alternative, suggestion (réservé aux gemmes)

**Contrainte de kill**:
La règle qui rejette un build d'équipe si, simulée au pire scénario, elle ne nettoie pas l'étage à
la fin de sa séquence ou perd un allié. Le rapport dit « Floor not cleared » avec ce qui manque.
_Avoid_: check damage (le verdict du simulateur, sans effet sur la recherche)

**Attaque groupée**:
Un skill qui fait attaquer des alliés avec le lanceur (« Ally Attack » de SWARFARM) : chacun joue
son S1 sur la même cible, avec ses stats, ses artefacts et ses passifs. Le suffixe ` with` d'un
tour choisit lesquels.
_Avoid_: coop, team up (le nom du skill d'Icaru)

**Aléa**:
Un événement tiré au hasard pendant un combat : un debuff résisté ou posé, les alliés d'une
attaque groupée. Chaque issue ouvre une branche de l'arbre des scénarios.
_Avoid_: RNG, random

**Scénario**:
Un chemin complet de l'arbre des aléas, de la première vague à la fin, avec sa probabilité et
son verdict (étage nettoyé ou raté).
_Avoid_: cas, run

**no_kill**:
Le suffixe d'un tour de séquence dont le skill ne doit pas tuer sa cible (par exemple pour garder
le passif de Teshar) : s'il la tue, la vague échoue.
_Avoid_: overkill (le nom de l'échec)
