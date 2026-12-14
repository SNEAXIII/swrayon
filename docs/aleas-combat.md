# Aléas du combat : les mauvais scénarios et leurs probabilités

[← README](../README.md) · [Simulateur de combat](simulateur-combat.md)

> Statut : **décidé** le 2026-12-14 (phase 1), rien n'est codé. La phase 2 (IA auto) est une
> [piste](piste-ia-monstres.md).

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

| Autres aléas | ★ aucun en phase 1 : crit sous 100 % (pas de crit), coups écrasés en désavantage (toujours) et variance (×0,972) restent au pire cas fixe. Brancher chaque coup doublerait l'arbre par coup ; avec `cap_crit`, le crit est souvent à 100 % |
| Optimiseur | ★ rien en phase 1 : la contrainte de kill garde son déroulé unique, effets à 100 %. Exiger une réussite minimale est une [piste](piste-reussite-minimale.md) |
| Affichage | ★ onglet Combat et `swrayon combat` : la probabilité de réussite par vague et pour l'étage, puis les scénarios ratés du plus probable au moins probable (« 2,25 % : DEF↓ de Shaina résistée ×2, Kuhn survit avec 4 210 PV »). Un clic rejoue un scénario dans la frise existante |
| Taille de l'arbre | ★ deux branches au même état (PV, cooldowns, buffs, barres d'attaque) fusionnent, leurs probabilités s'additionnent ; une branche ratée s'arrête là (comme le run actuel à la première vague ratée). Au-delà de 100 000 états, on arrête et on affiche « X % non exploré ». Exact sous le plafond |

## À vérifier avant de coder

- « Up to 3 based on defense » (Team Up d'Icaru) : combien d'alliés selon quelle DEF, et tirés
  comment. Hypothèse en attendant : toute combinaison possible, à probabilités égales.
- Un effet « Guaranteed… » ou « can't be resisted » ne fait pas de jet de résistance.
- Les ennemis immunisés (boss) : le debuff n'est pas posé, sans aléa.
- Le passif de Shaina (DEF↓ à chaque attaque) : un jet par attaque, chance SWARFARM × résistance.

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
