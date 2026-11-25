# swrayon

Un optimiseur de runes Summoners War en Rust (rayon) qui part de mon export SWEX et rune
automatiquement un groupe de monstres selon mes critères, mes priorités et mes speed tunes.

## Choix actuels

- Entrée : export SWEX JSON. Seules les runes sont optimisées (projetées en +15) ; les artefacts
  équipés comptent dans les stats.
- Pool : tout le compte sauf les monstres exclus ; les runes RTA sont ignorées.
- Critères par monstre : minimums, sets, main stats, score pondéré, priorité.
- Speed tune V1 : contraintes « A ≥ B + n » et paliers de tickrate, avec lead et tours.
- Répartition : mode glouton ou mode équilibré.
- Résultat : provenance de chaque rune, coût de retrait par monstre, liste des donneurs.
- CLI native en Rust + rayon, critères dans un fichier TOML.

## Fiches

- [Périmètre V1](docs/perimetre.md)
- [Interface](docs/interface.md)
- [Piste : optimiser les artefacts](docs/piste-artefacts.md)
- [CONTEXT.md](CONTEXT.md) : le vocabulaire du projet
