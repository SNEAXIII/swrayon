# swrayon

Optimiseur de runes Summoners War (Rust, rayon, egui). Voir [README](README.md), le glossaire
[CONTEXT.md](CONTEXT.md) et les fiches de `docs/`.

## Raccourcis : toujours les noter

Chaque décision prise par simplicité ou par flemme (un cas ignoré, une approximation, une valeur
en dur, une fonctionnalité repoussée) est enregistrée, jamais laissée implicite :

- dans le code, un commentaire `// ponytail:` à l'endroit du raccourci, qui nomme sa limite ;
- dans [docs/dette-technique.md](docs/dette-technique.md), une ligne « Raccourci | Limite | Quand
  y revenir », y compris pour ce qui n'est pas encore codé ;
- dans la fiche du sujet, si elle en a une.

Exemple : les artefacts intangibles ignorés pour l'instant.

## Données

Les exports de `data/` contiennent un jeton de session : ne jamais les committer.
