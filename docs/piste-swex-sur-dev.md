# Piste : faire tourner SWEX sur la machine de dev

[← README](../README.md) · [intégration au jeu](integration-jeu.md)

**Statut : écartée le 2026-12-14.** SWEX reste sur le PC de jeu (Windows), son plugin envoie le
flux à `dev`.

## Pourquoi ça ne marche pas tel quel

Le jeu Steam n'utilise pas de proxy configuré. Le « mode Steam » de SWEX contourne ça, et il
n'existe que sous Windows (`process.platform == 'win32'` dans `app/proxy/SWProxy.js`) :

1. il écrit dans le fichier `hosts` de Windows les 6 serveurs du jeu
   (`summonerswar-{eu,gb,sea,jp,kr,cn}-lb.qpyou.cn`) vers `127.11.12.13` à `.18` ;
2. sur chacune de ces adresses, un petit relais (`app/steamproxy/transparent_proxy.js`) écoute le
   port 443 et ouvre un `CONNECT <serveur>:443` vers le proxy MITM de SWEX en `127.0.0.1:8080` ;
3. le certificat de SWEX est installé côté Windows pour que le jeu accepte le MITM.

Sous NixOS, SWEX ne tourne qu'en proxy HTTP ordinaire, que le jeu n'emploie pas.

## Ce qu'il faudrait

| Où | Quoi |
|---|---|
| Windows | les entrées `hosts` et les 6 relais vers `dev:8080` au lieu de `127.0.0.1:8080` : un script à écrire, ou un SWEX modifié |
| Windows | le certificat de la CA de SWEX **de `dev`**, installé comme aujourd'hui |
| `dev` | SWEX (AppImage) en proxy normal, sans écran (Xvfb ou mode serveur de SWEX), port 8080 ouvert sur `tailscale0` |

## Verdict

| Critère | SWEX sur Windows + plugin ★ | SWEX sur `dev` |
|---|---|---|
| Ce qui tourne sur Windows | SWEX | `hosts`, 6 relais, certificat : pas moins de choses |
| `dev` éteint ou Tailscale coupé | le flux s'arrête, **le jeu marche** | **le jeu ne se connecte plus** |
| Latence de jeu | aucune ajoutée | chaque requête du jeu passe par `dev` |
| Maintenance | chemin officiel de SWEX | script ou fork à suivre à chaque version de SWEX |

On n'y gagne presque rien sur Windows, et le jeu dépend alors de la machine de dev.

## Ce qui la rendrait intéressante

- SWEX qui sait relayer le mode Steam vers un proxy distant (option officielle) ;
- ou l'envie de ne plus rien installer sur Windows du tout, ce que cette piste n'offre pas.

## Sources

- [SWEX, `app/proxy/SWProxy.js`](https://github.com/Xzandro/sw-exporter/blob/master/app/proxy/SWProxy.js)
- [SWEX, `app/steamproxy/transparent_proxy.js`](https://github.com/Xzandro/sw-exporter/blob/master/app/steamproxy/transparent_proxy.js)
