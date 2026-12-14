# Piste : la GUI dans le navigateur

[← README](../README.md) · [intégration au jeu](integration-jeu.md)

**Statut : écartée le 2026-12-14.** La cible est une appli Windows native, tout chez le joueur.

egui tourne dans un navigateur (eframe se compile en WebAssembly). Deux façons de s'en servir :

| Forme | Ce qui coince |
|---|---|
| **Hébergée** : moteur sur un serveur, interface egui en wasm | le serveur reçoit les comptes de tous les joueurs (données personnelles, RGPD) ; l'optimiseur mange tous les cœurs pendant des minutes : la facture grandit avec chaque joueur (c'est sans doute pourquoi le team builder de SW Lens est payant) ; ça dépend d'une machine qu'il faut tenir en ligne |
| **Statique** : tout en wasm dans le navigateur du joueur (GitHub Pages) | rayon multi-thread demande `wasm-bindgen-rayon` et les en-têtes COOP/COEP (absents de GitHub Pages sans contournement) ; pas de `std::fs` : export, TOML et caches à charger à la main ; `ureq` et `tiny_http` ne compilent pas ; une page ne peut pas recevoir le POST du plugin, il faudrait que SWEX serve le flux et que le navigateur accepte d'aller le chercher sur `localhost` |

L'appli native n'a aucun de ces problèmes : tous les cœurs, le disque, le réseau local, et rien
ne quitte le PC du joueur.

## Ce qui la rendrait intéressante

- Jouer sans PC Windows sous la main (consulter ses builds depuis le téléphone) : une vue en
  lecture seule, servie par l'appli du joueur sur son réseau, suffirait.
- Des joueurs prêts à payer l'hébergement, si l'outil devient un service.
