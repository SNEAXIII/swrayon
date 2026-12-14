# Ticks, tours et cuts

[← README](../README.md)

Comment le jeu décide qui joue, et ce que swrayon en simule. Relevé le 2026-11-25.

## Vitesse de combat

`ceil(base × (1 + bonus du compte + lead + 0,25 si Swift) + vitesse des runes)`

- **Bonus du compte** : 15 % de vitesse. C'est l'ancien Sky Tribe Totem : le bâtiment n'existe
  plus, mais son effet est passé dans les compétences d'invocateur (patch 8.1.4). Il est réglable
  par `bonus_vitesse` (15 par défaut).
- **Arrondi** : `ceil` de l'expression entière, comme GAC et Ellia's Wiki.

## Tours

| Règle | Valeur |
|---|---|
| Gain de barre par tick | `0,07 × vitesse de combat` % (raid 4,5 %, RTA 1,5 % : non gérés) |
| Qui joue | le monstre dont la barre atteint 100 %, la plus haute en premier |
| Égalité parfaite | le plus à gauche ; entre deux équipes, l'attaquant |
| Égalité de vitesse entre alliés | le plus à gauche joue d'abord |
| Après un tour | la barre repart de 0 (le surplus est perdu) |
| Entre deux tours | un tick passe |
| Full boost (Konamiya) | la cible reçoit +100 % au tick suivant |

**Cut** : un ennemi joue après le premier tour de ton équipe et avant que chacun de tes monstres
ait joué une fois. Pour l'éviter : le booster doit dépasser tous les ennemis, et l'ordre entre tes
monstres se règle avec des speed tunes.

Un ennemi qui joue **avant tous** tes monstres n'est pas un cut. Pour qu'il en soit un sur une
vague, `before_enemies = true` dans son `[[team.wave]]` : l'équipe doit ouvrir cette vague, donc
son plus rapide doit valoir au moins le plus rapide des ennemis de la vague (« an enemy at 175 SPD
plays before Julie »). Avant le premier tour, rien ne bouge les barres : la comparaison des
vitesses suffit.

**Boost décalé** : la cible d'un full boost doit jouer au tour qui suit celui de son booster. Si
quelqu'un d'autre joue entre les deux, allié ou ennemi, c'est un cut (« boost de Teon décalé :
Luna joue avant Teshar »). Un monstre qui se boost lui-même (Luna) n'est pas concerné : il
rejoue quand sa barre passe devant, comme dans la chaîne de GAC.

## Ce que swrayon fait

- ★ Une équipe déclare ses ennemis par leur vitesse et ses full boosts. Le simulateur rejoue les
  ticks à 7 % et affiche l'ordre des tours et le premier cut, boost décalé compris. Il continue
  jusqu'à ce que chacun ait joué et que les tours boostés dus soient joués. `--debug` montre les
  barres de chacun à chaque tour.
- L'optimiseur cherche avec les speed tunes, y compris face à une vitesse fixe (`"A >= 170"`). En
  mode priorité, la simulation est une contrainte d'équipe : un cut, boost décalé compris, écarte
  la solution et déclenche le retour en arrière. Le mode équilibré ne coupe pas une équipe qui ne
  l'était pas.
- Un speed tune sans écart (`"A >= B"`) suit l'ordre de `membres` : écart de 0 si A est placé
  avant B (à vitesse égale, A joue déjà d'abord), de 1 si A est placé après B. Un écart écrit
  (`"A >= B + 0"`, `"A >= B + 3"`) reste tel quel.
- Boosts partiels, buff de vitesse, retraits de barre : voir la [dette technique](dette-technique.md).

## Sources

- [GAC - Giant Abyss Calculator](https://ringularitty.github.io/swtoolbox/gac.html), et son code [calculations.js](https://github.com/RINGULARITTY/swtoolbox) : `Math.ceil(base * (1 + totemSpd / 100) + runeSpd)`, `totemSpd: 15`, tick `7/100`, barre remise à 0 après un tour, Konamiya donne +100 au tick suivant
- [Attack Bar, Ellia's Wiki](https://elliabot.neocities.org/game_mechanics/attack_bar/) : formule avec `ceil`, ticks 7 % / 4,5 % / 1,5 %, égalités
- [SWGT, Speed Tick Bracket Calculator](https://swgt.io/controllers/faq/view?faqEntryID=39)
