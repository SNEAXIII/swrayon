# swrayon

Un optimiseur de runes Summoners War en Rust (rayon) qui part de mon export SWEX et rune
automatiquement un groupe de monstres selon mes critères, mes priorités et mes speed tunes.

## Choix actuels

- Entrée : export SWEX JSON. Seules les runes sont optimisées (projetées en +15) ; les artefacts
  équipés comptent dans les stats.
- Pool : tout le compte sauf les monstres exclus, à partir de +12 (réglable) ; les runes RTA sont
  ignorées.
- Critères par monstre : minimums, sets, main stats, score pondéré en rolls, priorité. Un
  minimum impossible est signalé avec la meilleure valeur atteignable.
- Speed tune V1 : contraintes « A ≥ B + n » (plafonds compris) et paliers de tickrate, sur la
  vitesse de combat avec le lead du contenu de l'équipe. Pas de bonus de vitesse du compte.
- Noms et leads : bestiaire SWARFARM mis en cache.
- Répartition : mode glouton ou mode équilibré.
- Résultat : provenance de chaque rune, coût de retrait par monstre, liste des donneurs.
- CLI native en Rust + rayon, critères dans un fichier TOML.

## Fiches

- [Périmètre V1](docs/perimetre.md)
- [Score et efficacité](docs/score.md)
- [Ce que contient l'export](docs/donnees-export.md)
- [Leads et données des monstres](docs/leads.md)
- [Interface](docs/interface.md)
- [Piste : optimiser les artefacts](docs/piste-artefacts.md)
- [CONTEXT.md](CONTEXT.md) : le vocabulaire du projet
