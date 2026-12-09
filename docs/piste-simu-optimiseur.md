# Piste : le simulateur fixe les minimums de l'optimiseur

[← README](../README.md) · [Simulateur de combat](simulateur-combat.md)

> Statut : **reportée** le 2026-12-09. En V1, le simulateur vérifie un build sans relancer
> l'optimiseur.

## L'idée

On lance une simulation. Si le build ne passe pas, on refait le runage avec des stats demandées
plus hautes. Plutôt que de boucler, on peut calculer directement le minimum : contre une cible de
5 000 PV et 1 000 DEF, tel skill doit faire X dégâts. Ce X devient le minimum `DMG` du monstre,
que l'optimiseur gère déjà ([EHP et dégâts](ehp-degats.md)). Le calcul passe par ATK, CD, les
bonus des artefacts et les autres bonus.

## Pourquoi plus tard

- Le simulateur doit d'abord exister et être juste.
- Les effets des artefacts (`Add'l by HP%`, `[S3/4] CD+`…) et les reliques ne sont pas encore
  dans la formule de dégâts.
- Une boucle simuler → réoptimiser coûte cher. Un minimum `DMG` calculé une seule fois est la
  version simple.

## Ce qui la relancerait

- Le simulateur livré, et validé sur GB12 Teshar.
- Un bouton « appliquer comme minimum » sur un « il manque X dégâts ».
