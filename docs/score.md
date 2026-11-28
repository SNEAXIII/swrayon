# Score et efficacité

[← README](../README.md)

Critère : un build doit se classer **uniquement sur les stats que le monstre veut**. Un roll max
de RES ne doit jamais battre un roll moyen d'ATK sur un monstre qui pousse l'ATK.

## Roll

Une stat se compte en **rolls** : sa valeur divisée par le roll max d'une substat de rune
légendaire 6★.

| Stat | 1 roll |
|---|---|
| SPD | 6 |
| CR | 6 |
| CD | 7 |
| HP% / ATK% / DEF% | 8 |
| RES / ACC | 8 |
| HP / ATK / DEF fixes | convertis en % de la stat de base du monstre, puis ÷ 8 |

## Score

`score = Σ poids(stat) × rolls(stat)`. Seules les stats choisies dans les critères du monstre ont un
poids. `DMG`, `EHP` et `EHP_D` prennent aussi un poids, avec 1 roll = +8 % de leur valeur sans
runes ([fiche](ehp-degats.md)). Toutes les autres comptent **zéro**, quelle que soit leur valeur.

**Plafonds de score** : CR et RES ne rapportent plus rien au-delà de 100, ni l'ACC au-delà de 85
(une cible résiste toujours à 15 %). `cap_acc` et `cap_crit` abaissent ce plafond au cap du
donjon. Ce n'est pas un maximum : un build au-dessus reste permis, son excédent ne compte pas.

**Efficacité** affichée : le score du build divisé par le score maximum théorique, c'est-à-dire
6 runes dont toutes les substats seraient des rolls max sur les stats pondérées. C'est un repère pour
toi, pas une variable de la recherche.

## Tickrate

À chaque tick, la barre d'attaque gagne `0,07 × vitesse de combat` %. Un monstre joue après
`ceil(100 / (0,07 × vitesse))` ticks. Un palier de tickrate se convertit donc en vitesse minimale :
5 ticks → 286, 6 ticks → 239.

## Caveats

- Les rolls max de référence sont ceux d'une rune légendaire 6★ hors meule et gemme. Une meule ou
  une gemme peut dépasser 1 roll : c'est normal.
- Avec des poids de 3, 2 ou 1, l'ordre des builds dépend surtout du rapport entre les poids, pas
  de leur valeur absolue.
