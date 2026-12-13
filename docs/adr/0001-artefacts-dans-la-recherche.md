# Artefacts optimisés dans la même recherche que les runes

La V1 laissait les artefacts en place ([piste](../piste-artefacts.md)). Le 2026-12-12, on décide de
les optimiser, et dans la **même** recherche que les runes, comme deux slots de plus filtrés par
dominance, plutôt qu'en deux temps (runes, puis artefacts). Raison : un build peut ne passer son
minimum `DMG` qu'avec le bon artefact (CD du S3, dégâts en plus), et une recherche en deux temps
l'écarterait avant d'avoir vu l'artefact. Comme les artefacts ne donnent ni SPD ni CR, le speed
tune n'est pas touché.

**Conséquence** : la recherche grossit d'environ 70 × 120 paires par build sans filtre ; tout
repose sur le filtre de dominance par monstre (garder seulement les artefacts utiles à ses critères).

**Amendement (2026-12-13).** Codé dans l'ordre : les 6 runes d'abord, puis l'artefact d'élément,
l'artefact d'archétype et la relique, et non en tête de la recherche, comme « deux slots de plus ». Avec les
artefacts en tête, chaque paire relançait une recherche de runes sous un seuil plus bas ; après
les runes, ils ne coûtent qu'aux feuilles. La décision (une seule recherche, pas deux temps)
tient. Voir [la fiche](../artefacts-reliques.md).
