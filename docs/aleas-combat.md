# Aléas du combat : les mauvais scénarios et leurs probabilités

[← README](../README.md) · [Simulateur de combat](simulateur-combat.md)

> Statut : phase 1 **codée** le 2026-12-16 (`src/combat/odds.rs`, bouton « Random events » de
> l'onglet Combat, fin de `swrayon combat`). La phase 2 (IA auto) est une
> [piste](piste-ia-monstres.md).

Objectif : au lieu d'un seul déroulé où tous les effets passent, lister les scénarios où l'étage
rate, avec leur probabilité. Exemple : la DEF↓ de Shaina est résistée (15 %), Icaru la fait
rejouer et elle est encore résistée (15 %), le boss ne tombe pas : 2,25 % de ce chemin.

Le déroulé principal du simulateur (et la contrainte de kill) pose toujours tous les effets à
100 % : c'est le meilleur cas pour les effets. L'arbre des aléas est calculé à côté.

## Décidé

| Sujet | Choix |
|---|---|
| Ordre | ★ **phase 1** : les aléas des effets et des attaques groupées, sur la séquence actuelle. **Phase 2** : l'IA auto (quel skill un monstre choisit), voir la [piste](piste-ia-monstres.md) |
| Méthode | ★ **arbre exact** : chaque aléa ouvre une branche par issue, avec sa probabilité ; on déroule tout l'arbre. Chaque feuille est un scénario lisible (« DEF↓ de Shaina résistée, puis résistée au reroll »). Monte-Carlo écarté : probabilités approchées, scénarios à regrouper à la main |
| Skills joués | ★ ceux de la séquence, ou de la liste de priorités, comme aujourd'hui. Pas d'IA en phase 1 |
| Attaques groupées | ★ **aléatoires** : chaque choix possible d'alliés (« 1 Chakram Dancer » avec Talia et Shaina dans l'équipe : l'une ou l'autre) est une branche, à probabilités égales. Autant d'alliés que le ` with` du tour en nomme (un sans ` with`), tirés parmi tous les alliés vivants possibles ; le ` with` reste le choix du déroulé principal |
| Debuff posé | ★ chance de l'effet (SWARFARM `effects[].chance`, 100 % sans chance écrite) × (1 − résistance), résistance = max(RES de la cible − ACC du lanceur, 15 %) ([fiche](cap-accu-crit.md)). ACC du lanceur : fiche + passifs de l'équipe (Shaina +25 %). Un effet « Guaranteed… » ne fait pas de jet de résistance. Seuls les debuffs de tes monstres sur les ennemis sont tirés ; ceux des ennemis sur tes monstres passent toujours (pire cas). Shaina, DEF↓ à 100 %, ACC cappée : 85 % par essai. Un debuff résisté est écrit sur la carte du tour |
| Variance des dégâts | ★ **comptée sans branche** (2026-12-16) : tes coups se jouent à la variance moyenne (×1) et chaque ennemi de l'objectif cumule l'écart type de la variance des coups reçus (triangulaire ±2,8 %, écart type 2,8 % / √6, sur la part du skill, pas les dégâts en plus). La marge (dégâts au-delà de ses PV au coup qui le tue) donne la chance qu'il meure quand même : Φ(marge / écart type). Une vague nettoyée en moyenne passe avec le produit de ces chances ; le reste est un scénario raté « low damage rolls ». Raison : au pire cas fixe (×0,972 sur chaque coup), la vague 1 de Punisher B10 ratait de 43 PV, alors qu'elle ne rate jamais en jeu (marge moyenne +508 pour un écart type de 84). Brancher chaque coup aurait multiplié l'arbre |
| Autres aléas | ★ aucun : crit sous 100 % (pas de crit) et coups écrasés en désavantage (toujours) restent au pire cas fixe ; les coups ennemis restent au haut de la variance (×1,028). Brancher chaque coup doublerait l'arbre par coup ; avec `cap_crit`, le crit est souvent à 100 % |
| Optimiseur | ★ rien en phase 1 : la contrainte de kill garde son déroulé unique, effets à 100 %. Exiger une réussite minimale est une [piste](piste-reussite-minimale.md) |
| Affichage | ★ onglet Combat (bouton « Random events », calcul en arrière-plan) et fin de `swrayon combat` : la probabilité de réussite par vague et pour l'étage, **ce qui fait rater** (chaque issue notable qui fait rater plus souvent que la moyenne : sa probabilité, et celle de rater quand elle arrive, de la plus grosse part des échecs à la plus petite), puis les scénarios ratés du plus probable au moins probable (« 0,2 % : wave 2: … — Shaina: DEF↓ on Ancient Intercessor resisted ×2; … »). Un clic rejoue un scénario dans la frise |
| Taille de l'arbre | ★ chaque scénario rejoue l'étage (son chemin d'issues imposé), les chemins **les plus probables d'abord** ; une branche ratée s'arrête là (comme le run principal à la première vague ratée). Au-delà de 100 000 scénarios, on arrête et on affiche « X % non exploré ». Exact sous le plafond. La fusion des branches au même état, décidée d'abord, n'est pas codée ([dette](dette-technique.md)) : Punisher's Crypt B10, 44 384 scénarios en 3 s en release |

## Encore à vérifier

- « Up to 3 based on defense » (Team Up d'Icaru) : combien d'alliés selon quelle DEF, et tirés
  comment. Codé : autant que le ` with` en nomme, à probabilités égales.
- Les ennemis immunisés (boss) : SWARFARM ne le dit pas, le debuff est tiré comme ailleurs.
- Le passif de Shaina (DEF↓ à chaque attaque) : un jet par cible touchée, à la fin du skill.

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
