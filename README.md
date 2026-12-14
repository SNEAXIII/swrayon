# swrayon

Un optimiseur de runes Summoners War en Rust (rayon) qui part de mon export SWEX et rune
automatiquement un groupe de monstres selon mes critères, mes priorités et mes speed tunes.

## Choix actuels

- Entrée : export SWEX JSON. Les runes (projetées en +15), les 2 artefacts et la relique de chaque
  monstre sont optimisés ensemble ; leurs effets entrent dans la fiche, `DMG` et le simulateur ;
  les runes et artefacts se partagent entre équipes en preset
  ([fiche](docs/artefacts-reliques.md)).
- Pool : tout le compte sauf les monstres exclus, à partir de +12 (réglable) ; les runes RTA sont
  ignorées.
- Critères par monstre : minimums, sets, main stats, score pondéré en rolls, priorité. Un
  minimum impossible est signalé avec la meilleure valeur atteignable. À venir : dégâts d'un
  skill en coup critique contre la cible de l'équipe, E.HP et E.HP D, en minimum et en poids.
- Speed tune V1 : contraintes « A ≥ B + n » (plafonds compris) et paliers de tickrate, sur la
  vitesse de combat (bonus du compte 15 %, lead, arrondi `ceil`) ; simulation des tours avec
  full boosts pour repérer les cuts.
- Noms et leads : bestiaire SWARFARM mis en cache.
- Répartition : mode priorité (exact, avec retour en arrière et simulation sans cut) ou mode
  équilibré ; runage `optimiser`, `garder` ou `negliger`, phénotypes.
- Résultat : provenance de chaque rune, coût de retrait par monstre, liste des donneurs.
- CLI native en Rust + rayon, critères dans un fichier TOML.

## Utilisation

1. Dépose ton export SWEX dans `data/` (ignoré par git : il contient ton jeton de session).
2. `cargo bestiary` récupère une fois les noms et les leads (SWARFARM). Relance-le une fois après
   cette mise à jour : le cache doit contenir l'archétype des monstres, sinon aucun artefact
   d'archétype (slot 2) n'est proposé.
3. Copie [`criteria.example.toml`](criteria.example.toml) dans `data/criteria.toml` et adapte-le.
4. `cargo opt data/criteria.toml` (ou `cargo gui` pour l'interface).
5. `cargo coherence [--sell 90] [--fast 10]` juge chaque rune du compte : archétype, cohérence, verdict, gemme
   et meules proposées ([fiche](docs/coherence-runes.md)).
6. `cargo combat <toml> [--team <nom>] [--build]` déroule chaque vague d'un donjon tour par tour et dit si elle
   tombe ([fiche](docs/simulateur-combat.md)) ; l'onglet Combat de `cargo gui` en donne la frise.
7. `cargo live [--listen 127.0.0.1:7777] [--out data/live]` reçoit le flux du plugin SWEX
   [`swex-plugin/swrayon-live.js`](swex-plugin/swrayon-live.js) : chaque évènement du jeu, et un
   export frais à chaque login dans `data/live/profile.json` ([fiche](docs/integration-jeu.md)).

Raccourcis ([`.cargo/config.toml`](.cargo/config.toml)) : `cargo opt <toml>`, `cargo current <toml>`,
`cargo gui`, `cargo bestiary`, `cargo coherence`, `cargo combat <toml>`, `cargo live`, `cargo tr` (tests en release).

## Options TOML des artefacts, des presets et des PV

Détail et exemples commentés : [`criteria.example.toml`](criteria.example.toml).

| Où | Option | Effet |
|---|---|---|
| `[[team]]` | `preset = true` (défaut) | les runes et artefacts de l'équipe servent aussi à d'autres équipes en preset ; un build par (monstre, équipe). `false` : exclusifs, comme hors équipe |
| `[[team]]` | `low_hp = 30` | PV du lanceur, en %, pour un tour `low` et `hp = "low"`, et des cibles pour `target_hp = "low"` |
| `[[monster]]` | `weights = { DMG = 3 }` (obligatoire en `optimize`) | poids du score, en rolls ; au moins un non nul, sinon la configuration est refusée. Un poids `DMG` demande un skill de dégâts |
| `[[monster]]` | `hp = "low"` | `DMG` avec le lanceur à `low_hp` % de ses PV ; absent : PV pleins |
| `[[monster]]` | `target_hp = "low"` | `DMG` de l'optimiseur avec les cibles à `low_hp` % de leurs PV (30 par défaut), pour tous les coups : CD d'artefact sur PV hauts ou bas, formules sur leurs PV actuels ; absent : PV pleins. Le simulateur suit les vrais PV |
| `[[monster]]` | `proposals = 3` | builds d'artefacts proposés au rapport (1 par défaut) |
| `[[monster]]` | `artifact_weights = { "CD S3" = 2 }` | poids, en rolls d'artefact (1 = roll max), d'un effet qui n'est pas dans la fiche ni dans `DMG` |
| `[[team.wave]]` | `before_enemies = true` | l'équipe ouvre cette vague : l'optimiseur garde son membre le plus rapide au moins à la vitesse du plus rapide ennemi de la vague (à égalité, l'allié joue d'abord), sinon c'est un cut. Pour un boss plus rapide que le trash (Punisher's Crypt, 175) |
| tour de `[[team.wave]]` | `… low`, `… full` | PV du lanceur à `low_hp` % ou pleins, pour les coups de ce tour |
| tour de `[[team.wave]]` | `… no_kill` | le skill ne doit pas tuer sa cible : sinon la vague échoue |
| tour de `[[team.wave]]` | `… with Talia, Shaina` | les alliés qui attaquent avec le lanceur (attaque groupée : jumelles, Team Up d'Icaru…), pour simuler le pire cas ; sans lui, le premier allié possible. Avant ` low` / ` no_kill` |

Une équipe dont tous les membres ont un build est simulée au pire scénario : elle doit nettoyer
l'étage, sinon le rapport dit « Floor not cleared ».

## Fiches

- [Périmètre V1](docs/perimetre.md)
- [Score et efficacité](docs/score.md)
- [EHP et dégâts](docs/ehp-degats.md)
- [Donjons](docs/donjons.md)
- [Accu et crit cappés sur le donjon](docs/cap-accu-crit.md)
- [Skill « ajouter une équipe »](docs/skill-ajout-equipe.md)
- [Ce que contient l'export](docs/donnees-export.md)
- [Leads et données des monstres](docs/leads.md)
- [Interface](docs/interface.md)
- [GUI](docs/gui.md)
- [Ticks, tours et cuts](docs/tours.md)
- [Cohérence de runes et gemmes](docs/coherence-runes.md)
- [Simulateur de combat](docs/simulateur-combat.md)
- [Dette technique](docs/dette-technique.md)
- [Artefacts et reliques](docs/artefacts-reliques.md)
- [Piste : optimiser les artefacts](docs/piste-artefacts.md) (faite)
- [Intégration au jeu, façon SW Lens](docs/integration-jeu.md) (cadrée)
- [Piste : SWEX sur la machine de dev](docs/piste-swex-sur-dev.md) (écartée)
- [Piste : GUI dans le navigateur](docs/piste-gui-web.md) (écartée)
- [ADR](docs/adr/) : les décisions difficiles à défaire
- [Piste : le simulateur fixe les minimums](docs/piste-simu-optimiseur.md) (faite : contrainte de kill)
- [CONTEXT.md](CONTEXT.md) : le vocabulaire du projet
