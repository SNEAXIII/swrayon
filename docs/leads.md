# Leads et données des monstres

[← README](../README.md)

L'export ne donne qu'un `unit_master_id` : ni nom, ni élément affichable, ni lead. Critères :
aucune saisie manuelle, et pas d'appel réseau à chaque lancement.

| Option | Saisie | Réseau |
|---|---|---|
| ★ Bestiaire SWARFARM mis en cache dans `data/`, rafraîchi par une commande | aucune | une fois, puis à la demande |
| Leads tapés dans le TOML | 133 monstres | aucun |
| Appel SWARFARM à chaque lancement | aucune | à chaque lancement |

## Règles retenues

- Chaque équipe déclare son **contenu** : `dungeon`, `arene`, `guilde` ou `general`.
- Un lead s'applique si sa zone vaut `general` ou correspond au contenu. Un lead d'élément ne
  touche que les monstres de cet élément.
- Les **minimums et maximums** portent sur les stats de la fiche du monstre en jeu (runes et
  artefacts, sans lead).
- Le **speed tune et les tickrates** portent sur la vitesse de combat, lead compris.

## Caveats

- SWARFARM est un service communautaire : s'il tombe, le cache existant continue de fonctionner.
- Le nom exact des champs de `/api/v2/monsters/` reste à confirmer au moment du dev.

## Sources

- [SWARFARM, `/api/v2/leader-skills/`](https://swarfarm.com/api/v2/leader-skills/?format=api) : 255 leads, avec la stat, le montant, la zone et l'élément
- [SWARFARM, exemple de fiche du bestiaire](https://swarfarm.com/api/bestiary/2384)
