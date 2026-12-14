# Piste : l'optimiseur exige une réussite minimale

[← README](../README.md) · [Aléas du combat](aleas-combat.md)

> Statut : **reportée** le 2026-12-14. En phase 1 des aléas, la contrainte de kill garde son
> déroulé unique, effets à 100 %.

## L'idée

Une option d'équipe `min_success` (par exemple 95 %) : la contrainte de kill déroule l'arbre des
scénarios d'un build et le rejette si l'étage passe moins souvent. Les builds gagneraient en
robustesse, par exemple plus d'ACC pour qu'un debuff passe.

## Pourquoi plus tard

- Chaque candidat coûterait des centaines de simulations au lieu d'une : la recherche serait bien
  plus lente.
- L'arbre des scénarios doit d'abord exister et être juste dans le simulateur.

## Ce qui la relancerait

- Un build qui rate souvent en jeu alors que la contrainte de kill le valide.
- Un arbre assez rapide pour tenir dans la boucle de recherche (fusion des états, bornes).
