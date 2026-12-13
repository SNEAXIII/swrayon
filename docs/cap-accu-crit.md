# Accu et crit cappés sur le donjon

> Deux options par monstre, à combiner avec n'importe quel phénotype : **capper l'accu** et
> **capper le crit**. Elles posent toutes seules le minimum (et coupent le poids) qu'il faut pour
> être cappé contre le pire ennemi des donjons de ses équipes. Remplace le phénotype `debuffeur`.
> Retour au [README](../README.md).

## Décisions

| Question | Choix |
|---|---|
| Forme | ★ deux cases par monstre (`cap_acc`, `cap_crit` dans `[[monstre]]`, cases dans l'onglet Monstres). Phénotype + options, sans bouton |
| Effet | ★ minimum de la stat = valeur cappée (le plus haut des deux si un minimum est déjà écrit) ; **poids plafonné** au cap (poids 1 s'il n'y en a pas) : au-delà, la stat ne rapporte plus rien. Le minimum force déjà le cap, donc le build retenu est le même qu'avec un poids nul, mais les runes qui portent la stat sont essayées plus tôt : teshar-astar 45 → 36,5 s, même résultat |
| Donjon | ★ ceux des équipes du monstre qui ont un `donjon`. Plusieurs : le pire. Aucun : avertissement, option sans effet |
| Ennemi visé | ★ le pire de **tous** les ennemis de toutes les vagues ; option `cap_boss` (case « Boss seulement ») : le boss seul, sa RES et son élément |
| Accu | ★ ACC min = RES max des ennemis − 15 (résistance = max(RES − ACC, 15 %)). GB12 et Necro B12 : RES 70 → ACC 55 |
| Crit | ★ CR min = 100 − lead CR de l'équipe − bonus d'élément |
| Bonus d'élément | ★ +15 seulement si le monstre a l'avantage sur **tous** les ennemis, sinon 0. Le désavantage (−15) n'est pas compté : on n'envoie pas un nuker désavantagé. Les ennemis Pure (cristaux, tours), neutres pour tous, sont ignorés : Lumière en Necro B12 → 85 |
| Lead CR | ★ lead « Critical Rate » du leader, s'il s'applique (général, donjon, élément du monstre). Plusieurs équipes : le plus faible |
| Phénotype `debuffeur` | ★ retiré ; la ligne « capé / manque X % » du rapport suit `cap_acc` |

Non comptés : le buff « Hausse taux crit » (+30 %), les skills qui ajoutent du crit, les passifs de
boss. Un ancien `donjons.json` sans l'élément des ennemis donne un bonus de 0 (le cas prudent) :
« Mettre à jour le bestiaire » le complète.

## Mécanique (sources de fans, à confirmer)

- Avantage d'élément : CR +15 %. Désavantage : CR −15 %, 50 % de coups écrasés (glancing),
  dégâts −30 % sur ces coups. Feu > Vent > Eau > Feu ; Lumière et Ténèbres l'un sur l'autre.
- Chance qu'un debuff soit résisté : max(RES cible − ACC lanceur, 15 %) ; donc ACC = RES − 15
  suffit, au-delà c'est perdu.
- SWARFARM ne donne aucune résistance au crit pour les ennemis de donjon : son `crit_bonus` est le
  crit de l'ennemi, pas une défense.

## Ce que disent Gemini et Grok (2026-11-28)

Réponses aux prompts ci-dessous, non vérifiées en jeu :

| Point | Gemini | Grok | swrayon |
|---|---|---|---|
| Avantage / désavantage | CR +15 / −15, glancing 50 % à −30 %, crushing +30 % | pareil | ★ conforme |
| Lumière ↔ Ténèbres | avantage mutuel | pareil | ★ conforme |
| Ennemis Pure | neutres : ni bonus ni malus | pareil | ★ ignorés pour le bonus d'élément (cristaux et tours) |
| Résistance | max(RES − ACC, 15) | pareil | ★ conforme |
| Lead CR | points ajoutés au CR ; General, Dungeon et Element en donjon, pas Arena ni Guild | pareil | ★ conforme |
| RES des boss B12 (GB, Necro) | 50 depuis la refonte « Reloaded » | ~60 | ★ **SWARFARM fait foi** : 69–70 (cache du 2026-11-28 ; GB12 vagues 60 / 70 / 58–60 / 69–70). Les IA se contredisent entre elles |
| Spiritual Realm | le boss divise le CR des attaquants par 2 | « réduit le CR » | non géré : `cap_crit` y est faux |

Décision : SWARFARM reste la source de vérité des stats d'ennemis, pas de RES écrite à la main.
À faire si besoin : refuser ou corriger `cap_crit` en Spiritual Realm.

## Passif de Shaina (2026-12-13)

Texte en jeu, confirmé par [sw-database](https://www.sw-database.com/shaina-fire-chakram-dancer)
et [summonerswarskyarena.info](https://summonerswarskyarena.info/monster/shaina-fire-chakram-review/) :
« The Accuracy will be increased by 25%. Weakens the enemy's Defense for 1 turn with every
attack. If there's Boomerang Warrior included in the ally team, the Boomerang Warrior's Accuracy
will also be increased by 25%. [Automatic Effect] ».

| Point | Réponse d'une IA (2026-12-13) | swrayon |
|---|---|---|
| +25 % d'ACC | permanent tant qu'elle vit, ajouté à la fiche avant le jet de résistance | ★ retiré du minimum `cap_acc` de Shaina et de chaque Boomerang Warrior (famille 220, Sabrina) de son équipe ; le rapport affiche « ACC 39 % (14 % + 25 % passive) » |
| Qui en profite | Shaina et les Boomerang Warriors, pas les autres Chakram Dancers (Talia) | ★ conforme |
| DEF↓ | 1 tour, à chaque attaque de Shaina, sur tous les ennemis touchés ; résistible | ★ codé au simulateur, toujours réussi comme les autres effets |
| RES de Punisher's Crypt B10 | cristaux ~30, Intercessor 54 en vague 3, boss 39 | ★ **SWARFARM fait foi** : cristaux 49, tours 30, Ancient Intercessor 54 (vague 2), Ancient Punisher 39. Max 54 → ACC 39, 14 sur la fiche avec Shaina |

## Pistes non retenues (pour plus tard)

- `cap_res` : RES pour résister aux debuffs des ennemis, depuis leur `accuracy_bonus` SWARFARM.
- Case « buff crit dans l'équipe » : −30 sur le CR requis quand un allié pose Hausse taux crit.
- Ennemi au choix (boss seul) plutôt que le pire : utile si le trash ne compte pas.

## Prompts pour Grok ou Gemini

1. « Summoners War: Sky Arena, patch actuel. Quel est exactement l'effet de l'avantage et du
   désavantage d'élément sur le taux de critique de l'attaquant (en points de %) ? Les coups
   écrasés (crushing) et les coups effleurés (glancing) : chances et multiplicateurs de dégâts.
   Les relations Lumière/Ténèbres. Cite des sources récentes (patch notes Com2uS, tests de
   joueurs datés) et signale ce qui a changé depuis 2020. »
2. « Summoners War : formule de résistance aux effets nuisibles (RES de la cible contre ACC du
   lanceur), plancher de 15 %, et cas particuliers : boss immunisés, mini-boss de Giant's Keep,
   Dragon's Lair, Necropolis, Steel Fortress, Punisher's Crypt, Spiritual Realm en B10/B12.
   Donne la RES de chaque boss et l'ACC qu'il faut pour être cappé. Sources datées. »
3. « Summoners War : un leader skill "Critical Rate +X%" s'applique-t-il en donjon de Cairos selon
   sa zone (General, Dungeon, élément) ? Existe-t-il des passifs de boss ou des effets de donjon
   qui réduisent le taux de critique des attaquants (Cairos, raids, Rift) ? Liste-les avec leurs
   valeurs et sources. »
4. « Pour un optimiseur de runes Summoners War, quelles autres stats ont un "cap" calculable
   depuis le contenu visé (vitesse vs ennemis, RES vs ACC des boss, PV pour survivre à un
   coup) ? Donne les formules et des exemples chiffrés en B12. »

## Sources

- [Hit table (wiki Summoners War)](https://summonerswar.fandom.com/wiki/Hit_table),
  [Attribute Advantage](https://summonerswar.fandom.com/wiki/Attribute_Advantage),
  [Critical Rate](https://summonerswar.fandom.com/wiki/Critical_Rate) (pages bloquées aux robots,
  résumées par la recherche web)
- [Guide: Accuracy and Resistance](https://summonerswar.fandom.com/wiki/Guide:Accuracy_and_Resistance),
  [r/summonerswar, accuracy and you (2016)](https://libreddit.winscloud.net/r/summonerswar/comments/4hw8da/guide_accuracy_and_you)
- API SWARFARM `/api/v2/levels/` : RES, `crit_bonus`, `accuracy_bonus` de chaque ennemi (lu le
  2026-11-28)
