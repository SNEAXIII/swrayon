# swrayon

Un optimiseur de runes Summoners War en Rust (rayon) qui part de mon export SWEX et rune
automatiquement un groupe de monstres selon mes critères, mes priorités et mes speed tunes.

## Choix actuels

- Entrée : export SWEX JSON. Runes **et** artefacts optimisés, runes projetées en +15.
- Pool : tout le compte sauf les monstres exclus ; les runes RTA sont ignorées.
- Critères par monstre : minimums, sets, main stats, score pondéré, priorité.
- Speed tune V1 : contraintes « A ≥ B + n » et paliers de tickrate, avec lead et tours.
- Rust + rayon.

## Fiches

- [Périmètre V1](docs/perimetre.md)
- [CONTEXT.md](CONTEXT.md) : le vocabulaire du projet
