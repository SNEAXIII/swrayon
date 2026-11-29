# Skill « ajouter une équipe »

> Un skill Claude Code, `add-team`, qui interroge le joueur (donjon, membres, rôle de chaque
> monstre, ordre des tours, survie) puis écrit les blocs `[[monster]]` et `[[team]]` du TOML.
> Le skill : [.claude/skills/add-team/SKILL.md](../.claude/skills/add-team/SKILL.md).
> Retour au [README](../README.md).

## Décisions

| Question | Choix |
|---|---|
| Emplacement | ★ dans le dépôt, `.claude/skills/add-team/` : versionné, et disponible pour tout testeur qui ouvre le dépôt avec Claude Code |
| Rôles | ★ demandés monstre par monstre (pas devinés depuis SWARFARM) |
| Speed tunes | ★ l'ordre des tours voulu donne la chaîne `A >= B` (l'égalité se départage à la position) ; les boosts sont demandés pour chaque booster ; les vitesses ennemies viennent du donjon |
| Fin | ★ `swrayon current` vérifie le fichier (noms, donjon, caps), puis le skill propose le calcul |
| Clés | ★ écrites en anglais ; un ancien fichier aux clés françaises reste lu |

## Critères par défaut des rôles

| Rôle | phenotype / slot 2 | poids | caps |
|---|---|---|---|
| nuker | `nuker` | `DMG = 3` | `cap_crit` d'office |
| swift nuker | `swift_nuker` | `DMG = 3, SPD = 1` | `cap_crit` d'office |
| debuffer | slot 2 SPD | `SPD = 2, EHP = 1` | `cap_acc` si le joueur dit oui (question posée, oui recommandé) |
| healer | slot 2 SPD | `EHP = 2, SPD = 1` | — |
| booster | slot 2 SPD | `SPD = 3, EHP = 1` | — |
| filler | `trash` (négligé, aucune stat) | — | — |

Une stat cappée ne s'écrit jamais à la main : pas de `CR` en `min` ou en `weights` avec
`cap_crit`, pas d'`ACC` avec `cap_acc` (le cap pose le minimum et un poids plafonné).

En plus : une question globale sur un minimum d'EHP par monstre, et les priorités proposées
(nukers d'abord, dans l'ordre des tours, puis supports), que le joueur réordonne.

## Caveats

- Un monstre n'appartient qu'à une équipe : le skill s'arrête et demande si un membre est déjà
  pris.
- `DMG` exige un skill de dégâts géré ; sinon le skill demande le slot ou repasse en
  `ATK = 1, CD = 1`.
- Le crit et l'accu cappés suivent les règles de [cap-accu-crit](cap-accu-crit.md) (pire ennemi
  du donjon, ou boss seul avec `cap_boss`).
