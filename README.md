# swrayon

Un optimiseur de runes Summoners War en Rust (rayon) qui part de mon export SWEX et rune
automatiquement un groupe de monstres selon mes critères, mes priorités et mes speed tunes.

## Choix actuels

- Entrée : export SWEX JSON. Seules les runes sont optimisées (projetées en +15) ; les artefacts
  sont ignorés depuis le 2026-12-03. À venir : artefacts optimisés avec les runes, reliques,
  leurs effets dans `DMG` et le simulateur, runes partagées entre équipes grâce aux presets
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
2. `cargo bestiary` récupère une fois les noms et les leads (SWARFARM).
3. Copie [`criteria.example.toml`](criteria.example.toml) dans `data/criteria.toml` et adapte-le.
4. `cargo opt data/criteria.toml` (ou `cargo gui` pour l'interface).
5. `cargo coherence [--sell 90] [--fast 10]` juge chaque rune du compte : archétype, cohérence, verdict, gemme
   et meules proposées ([fiche](docs/coherence-runes.md)).
6. `cargo combat <toml> [--team <nom>] [--build]` déroule chaque vague d'un donjon tour par tour et dit si elle
   tombe ([fiche](docs/simulateur-combat.md)) ; l'onglet Combat de `cargo gui` en donne la frise.

Raccourcis ([`.cargo/config.toml`](.cargo/config.toml)) : `cargo opt <toml>`, `cargo current <toml>`,
`cargo gui`, `cargo bestiary`, `cargo coherence`, `cargo combat <toml>`, `cargo tr` (tests en release).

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
- [Piste : optimiser les artefacts](docs/piste-artefacts.md) (reprise)
- [ADR](docs/adr/) : les décisions difficiles à défaire
- [Piste : le simulateur fixe les minimums](docs/piste-simu-optimiseur.md)
- [CONTEXT.md](CONTEXT.md) : le vocabulaire du projet
