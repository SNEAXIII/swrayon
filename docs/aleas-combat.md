# Aléas du combat : les mauvais scénarios et leurs probabilités

[← README](../README.md) · [Simulateur de combat](simulateur-combat.md)

> Statut : **en exploration** depuis le 2026-12-14. Rien n'est codé.

Objectif : au lieu d'un seul déroulé où tous les effets passent, lister les scénarios où l'étage
rate, avec leur probabilité. Exemple : la DEF↓ de Shaina est résistée (15 %), Icaru la fait
rejouer et elle est encore résistée (15 %), le boss ne tombe pas : 2,25 % de ce chemin.

Aujourd'hui, le simulateur pose tous les effets à 100 % (ligne « Chances » de sa
[fiche](simulateur-combat.md)) : c'est le meilleur cas pour les effets.

## Décidé

| Sujet | Choix |
|---|---|
| Ordre | ★ **phase 1** : les aléas des effets et des attaques groupées, sur la séquence actuelle. **Phase 2** : l'IA auto (quel skill un monstre choisit), voir la [piste](piste-ia-monstres.md) |
| Méthode | ★ **arbre exact** : chaque aléa ouvre une branche par issue, avec sa probabilité ; on déroule tout l'arbre. Chaque feuille est un scénario lisible (« DEF↓ de Shaina résistée, puis résistée au reroll »). Monte-Carlo écarté : probabilités approchées, scénarios à regrouper à la main |
| Skills joués | ★ ceux de la séquence, ou de la liste de priorités, comme aujourd'hui. Pas d'IA en phase 1 |
| Attaques groupées | ★ **aléatoires** : chaque choix possible d'alliés (« 1 Chakram Dancer » avec Talia et Shaina dans l'équipe : l'une ou l'autre) est une branche, à probabilités égales |
| Debuff posé | ★ chance de l'effet (SWARFARM `effects[].chance`) × (1 − résistance), résistance = max(RES de la cible − ACC du lanceur, 15 %) ([fiche](cap-accu-crit.md)). Shaina, DEF↓ à 100 %, ACC cappée : 85 % par essai |

## Ouvert

- Quels autres aléas brancher : crit sous 100 %, coups écrasés en désavantage, variance.
- Ce que l'optimiseur en fait : la contrainte de kill reste-t-elle au seul meilleur cas des
  effets, ou exige-t-elle une probabilité de réussite ?
- Ce qu'on affiche : probabilité de réussite par vague et par étage, liste des scénarios ratés.
- La taille de l'arbre sur un étage entier (les états passent d'une vague à l'autre).

## Données

- **SWARFARM** (`/api/v2/skills/`, lu le 2026-12-14) : chance, cible et note de chaque effet,
  cooldown, `random`. Aucune règle d'IA (choix du skill).
- **SWARFARM** (`/api/v2/levels/`) : la RES de chaque ennemi.
- **Luck Sack** : affiche l'IA des monstres (règles par skill, voir la [piste](piste-ia-monstres.md)).
  Derrière Cloudflare, illisible par un robot ; pas d'API connue.

## Sources

- [API SWARFARM, skill 863 (Dark Force)](https://swarfarm.com/api/v2/skills/863/)
- [swarfarm/swarfarm](https://github.com/swarfarm/swarfarm) : les fichiers du jeu demandent des
  clés de déchiffrement que l'auteur ne distribue pas
- [Com2uS forum : Custom Monster AI](https://forum.com2us.com/forum/main-forum/summoner-s-war/suggestions-aa/408602-suggestion-custom-monster-ai),
  [Monster Skill Priority Selection](https://forum.com2us.com/forum/main-forum/summoner-s-war/suggestions-aa/1850334-monster-skill-priority-selection) :
  l'IA auto n'est pas réglable par le joueur
