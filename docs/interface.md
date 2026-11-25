# Interface

[← README](../README.md)

Critère n°1 : la performance maximale de la recherche. Ensuite : le temps de dev et la facilité à
rééditer les critères.

| Option | Perf de la recherche | Dev en plus | Critères |
|---|---|---|---|
| ★ CLI native + `criteres.toml` | rayon natif, tous les cœurs | aucun | fichier texte versionnable, un par contenu |
| Tauri (moteur Rust, UI web) | identique (le moteur tourne en natif) | ~1-2 jours | formulaires |
| Serveur local axum + HTML | identique | ~1 jour | formulaires |
| Web statique en WASM | moindre : threads WASM, SharedArrayBuffer, en-têtes COOP/COEP | ~1 jour + config | formulaires |

## Caveats

- Dans les trois options natives, l'interface ne change rien à la vitesse : c'est le moteur qui
  compte. Le choix de la CLI porte sur le temps de dev.
- Le moteur vit dans une lib séparée de la CLI, pour qu'une UI Tauri puisse se brancher plus tard.
- SWOP Pro calcule sur le GPU. Ce n'est pas l'objet ici : rayon parallélise sur le CPU.
