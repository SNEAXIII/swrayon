# Runes et artefacts exclusifs par équipe, pas par compte

Depuis les presets de deck (2026-04-30), une même rune ou un même artefact peut équiper des
monstres de plusieurs presets à la fois. Le 2026-12-12, on décide qu'une rune n'est exclusive
qu'**au sein d'une équipe** (`preset = true` par défaut) : deux équipes de contenus différents
piochent chacune dans tout le pool et s'optimisent seules, en parallèle. Un lecteur supposerait
qu'une rune ne porte qu'un monstre : c'est vrai seulement pour les monstres hors équipe, qui
gardent l'équipement physique, avec donneurs et coût de retrait.

**Conséquence** : la priorité ne départage plus les équipes entre elles ; une équipe en preset
n'a ni donneurs ni coût de retrait.

**Révision du 2026-12-13** : le rapport montre de nouveau, pour une équipe en preset, les runes
prises aux autres monstres et leur coût de retrait : prendre une rune portée par un autre monstre
coûte, preset compris (vérifié en jeu) ; une pièce partagée par deux équipes compte une fois dans le total.
