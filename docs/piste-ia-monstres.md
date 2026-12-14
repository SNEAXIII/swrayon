# Piste : l'IA auto des monstres

[← README](../README.md) · [Aléas du combat](aleas-combat.md)

> Statut : **reportée** le 2026-12-14, en phase 2 des [aléas du combat](aleas-combat.md). La
> phase 1 garde les skills de la séquence.

## L'idée

En auto, le jeu choisit le skill de chaque monstre selon des règles par skill. Luck Sack les
affiche, par exemple pour Dark Force (S3) :

| Rang | Skill | Règle | Type |
|---|---|---|---|
| 1 | S3 Dark Force | toujours à PV pleins ; sinon 50 %, ou toujours si un ennemi est sous 30 % de PV | aléatoire |
| 2 | S2 Poison Shot | 75 %, ou toujours si un ennemi est sous 30 % de PV | aléatoire |
| ↩ | S1 Double Shot | quand aucun autre skill n'est choisi | repli |

Avec ces règles, chaque choix aléatoire devient une branche de l'arbre des scénarios : on
simulerait le « derp » (le S2 au lieu du S3) et sa probabilité.

## Pourquoi plus tard

- SWARFARM ne donne pas ces règles. Elles viennent des fichiers du jeu, chiffrés.
- Luck Sack est derrière Cloudflare et n'a pas d'API connue.
- La phase 1 (effets résistés, attaques groupées) sert déjà sans elles.

## Ce qui la relancerait

- Une réponse de l'auteur de Luck Sack : un export ou une API des règles d'IA.
- Sinon, une saisie à la main des règles des monstres de tes équipes dans le TOML.
