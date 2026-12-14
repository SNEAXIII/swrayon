# Piste : l'IA auto des monstres

[← README](../README.md) · [Aléas du combat](aleas-combat.md)

> Statut : **reportée** le 2026-12-14, en phase 2 des [aléas du combat](aleas-combat.md). La
> phase 1 garde les skills de la séquence.

## L'idée

En auto, le jeu choisit le skill de chaque monstre selon des règles par skill. Luck Sack les
affiche, par exemple pour Luna (Ténèbres) :

| Rang | Skill | Règle | Type |
|---|---|---|---|
| 1 | S3 Dark Force | toujours à PV pleins ; sinon 50 %, ou toujours si un ennemi est sous 30 % de PV | aléatoire |
| 2 | S2 Poison Shot | 75 %, ou toujours si un ennemi est sous 30 % de PV | aléatoire |
| ↩ | S1 Double Shot | quand aucun autre skill n'est choisi | repli |

Avec ces règles, chaque choix aléatoire devient une branche de l'arbre des scénarios : on
simulerait le « derp » (le S2 au lieu du S3) et sa probabilité.

## Pourquoi plus tard

- SWARFARM ne donne pas ces règles. Elles viennent des fichiers du jeu, chiffrés.
- Luck Sack est derrière Cloudflare, sans API, et son auteur vend son app : pas d'export gratuit
  à attendre (2026-12-14).
- La phase 1 (effets résistés, attaques groupées) sert déjà sans elles.

## Source retenue : la saisie à la main

★ Les règles des monstres de tes équipes, lues sur Luck Sack et écrites dans le TOML, pour ton
usage : quelques lignes par équipe, pas de copie de sa base. Forme envisagée : la liste de
priorités existante, avec une chance et des conditions qui forcent le skill.

```toml
# Rang 1 : toujours à PV pleins ou si un ennemi est sous 30 %, sinon 50 %. Repli : S1.
script.Luna = ["S3 if full_hp or enemy_hp<30 else 50%", "S2 if enemy_hp<30 else 75%", "S1"]
```

Chaque « else X % » devient un aléa de l'arbre des scénarios. Le vocabulaire des conditions
reste à fixer au moment de coder (PV du lanceur, PV d'un ennemi, debuff présent…).

## Règles floues de Luck Sack

Luck Sack résume les tables du jeu sans tout montrer. Trois cas lus le 2026-12-14 :

| Monstre | Règle affichée | Ce qui manque | Choix |
|---|---|---|---|
| Pater (Druid Ténèbres), S3 Moonlight Grace | 75 %, « ou plus » quand des alliés ont des effets nuisibles, toujours avec une Bombe | de combien la chance monte par debuff | ★ 75 %, 100 % avec une Bombe. Le simulateur ne pose presque pas de debuffs sur tes alliés : la hausse ne jouerait de toute façon pas |
| Fran (Fairy Queen Lumière), S3 Fairy's Blessing | 75 %, ou toujours si un allié est sous 30–60 % de PV, choqué ou sous Death Aura | ce qui fixe le seuil dans la fourchette | ★ un seul seuil écrit dans le TOML ; on prend la borne qui t'arrange le moins (60 % si ce skill est le « derp ») |
| Fran, S2 Purify | « Chance-based », mais « seulement si » un allié est sous 30–60 %, choqué ou sous Death Aura | aucune chance chiffrée | ★ condition seule, sans chance : 100 % quand elle passe |

Choc, Death Aura et Bombe ne sont pas joués par le simulateur (contrôles ignorés) : ces
conditions ne passeraient jamais tant qu'il ne les pose pas.

## Ce qui la relancerait

- La phase 1 des [aléas](aleas-combat.md) livrée.
- Une équipe farmée en auto dont un « derp » fait rater l'étage en jeu.
