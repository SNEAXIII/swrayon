# Intégration au jeu, façon SW Lens

[← README](../README.md)

> Statut : **exploration** ouverte le 2026-12-14. Rien n'est codé. Question de départ : brancher
> swrayon sur le jeu comme SW Lens, au lieu de recharger un export SWEX à la main ?

## Ce que fait SW Lens

Relevé le 2026-12-14. Les pages de swlens.io refusent les lecteurs automatiques (403) : ce qui
suit vient des extraits des moteurs de recherche et des pages tierces, à revérifier dans un
navigateur.

| Brique | Comment | Plateforme |
|---|---|---|
| Rune Lens (navigateur) | partage de la fenêtre du jeu dans Chrome/Edge, cadre tracé à la main sur le panneau de la rune, **OCR** du texte anglais → score, verdict garder/vendre | toute version affichée sur le PC |
| SWLens Client | appli Windows 10/11 **gratuite** qui « embarque » la version Steam et dessine le score par-dessus le jeu, sans partage de fenêtre ; position du panneau déjà connue | Steam, Windows |
| SWLens Connect | synchro du compte **à chaque connexion** : soit en interne sur Steam sans SWEX, soit par un **plugin SWEX** que le client installe dans `plugins/` | Steam (interne) ; SWEX partout |
| Builders (arène, WGB…) | sur le site, à partir de 4,99 $ | web |

Ce que l'OCR leur coûte : la langue anglaise imposée, un cadre à placer (version navigateur), et une
lecture que tu juges mauvaise. Le dépôt [swlens-beyond](https://github.com/djluis48/swlens-beyond)
(Python, PyInstaller, 0 étoile) refait la même chose : capture du panneau, OCR, fenêtre
transparente « KEEP / SELL » par-dessus.

## Les deux canaux possibles

### Réseau : SWEX et son API de plugins ★

SWEX est vivant : **v1.1.0 du 2026-10-05** (Electron 44, Apache-2.0, 461 étoiles). Mécanique, lue
dans `app/proxy/SWProxy.js` :

- un proxy MITM (`http-mitm-proxy`) avec un certificat maison ; en **mode Steam** (Windows
  seulement), il écrit les hôtes Com2uS dans le fichier `hosts` et installe le certificat ;
- `smon_decryptor.js` déchiffre chaque requête et réponse de l'API du jeu ;
- chaque commande est émise deux fois aux plugins : sous son nom (`HubUserLogin`,
  `BattleDungeonResult_V2`, `upgradeRune_v2`, `SellRune`, `EquipRune`…) et en `apiCommand`.
  Les objets sont gelés depuis la v1.0.0 : un plugin lit, il ne modifie rien.

Plugins fournis utiles ici : `profile-export` (le JSON que swrayon lit déjà, écrit à chaque
`HubUserLogin`) et `live-sync` (journal des drops, ventes, montées, équipements pour SWOP, dans
`live/*-live-*.json`).

Conséquence : **pour une rune qui tombe ou qu'on monte, pas besoin de vision du tout**. La réponse
de `BattleDungeonResult_V2` ou de `upgradeRune_v2` contient la rune exacte ; `cargo coherence`
sait déjà la juger.

### Vision : capture d'écran et modèle maison

Nécessaire seulement pour ce qui ne passe pas par le réseau : **parcourir l'inventaire** (ouvrir
une rune n'envoie a priori aucune requête, à vérifier avec `full-logger`).

Idée qui rend la vision bien plus simple que l'OCR de SW Lens : avec un inventaire tenu à jour par
le canal réseau, il ne s'agit plus de *lire* une rune mais de la **reconnaître parmi ~4 500
connues**. Il suffit de détecter le panneau (YOLO léger sur CPU, ou même du template matching :
l'interface est fixe à résolution donnée), puis de classer quelques champs à vocabulaire fermé :
icône du set, slot, niveau, main stat, 4 subs. Une valeur mal lue se corrige par l'appariement.
Indépendant de la langue si l'on classe des icônes et des chiffres plutôt que du texte.

## Options

| Option | Ce que ça apporte | Coût | Risque |
|---|---|---|---|
| ★ A. Plugin SWEX → swrayon | export toujours frais sans clic ; verdict `coherence` sur chaque drop et chaque montée, en notification ou dans la GUI | un fichier JS de ~100 lignes qui écrit un JSON par évènement ou parle à swrayon en local ; un watcher côté Rust | dépend de SWEX (mis à jour à chaque changement de chiffrement) |
| B. A + overlay | le verdict affiché par-dessus le jeu au drop | fenêtre egui transparente, toujours au-dessus, clic traversant (winit le permet sous Windows et X11, mal sous Wayland) | placement selon la résolution |
| C. Vision d'inventaire | verdict en parcourant l'inventaire, comme Rune Lens mais juste | dataset de captures annotées, détecteur + classifieurs CPU, appariement | le plus long ; casse à chaque refonte graphique |
| D. Proxy maison en Rust | plus de dépendance à SWEX | réécrire MITM, certificats, `hosts`, **déchiffrement** de l'API | refaire et maintenir ce que SWEX maintient : écarté |

Ordre conseillé : A, puis B, puis C si l'envie d'un projet vision tient toujours. A rend B et C
plus simples (inventaire à jour pour l'appariement).

## Décision : rien d'automatique en jeu

Prise le 2026-12-14 : **l'outil lit et affiche, le joueur fait chaque action.** Aucune vente,
aucun clic, aucune touche, aucune macro, aucune requête envoyée au serveur par swrayon ou par
son plugin. L'auto-vente que tente swlens-beyond est exclue.

Pourquoi : les conditions Hive/Com2uS interdisent les logiciels tiers qui donnent un « automated
access » au service, et les programmes « auto » et « macro » sont cités par leur nom. C'est la
ligne que l'éditeur sanctionne le plus clairement.

Ce que ça ne règle pas : le même texte interdit aussi, en bloc, tout logiciel tiers non autorisé,
la rétro-ingénierie et le contournement des protections. Lu à la lettre, SWEX (qui déchiffre le
trafic), un overlay et même un émulateur (le support Com2uS le dit pour les émulateurs) sont déjà
hors des clous. SWEX que tu utilises pour l'export est dans le même cas que l'option A : celle-ci
n'ajoute pas de risque de nature nouvelle, seulement un usage plus fréquent.

| Action | Statut |
|---|---|
| Lire l'export ou les évènements SWEX, juger, afficher | ★ retenu (zone grise, comme l'export actuel) |
| Capture d'écran pour reconnaître une rune | retenu si l'option C se fait (zone grise) |
| Vendre, monter, équiper, cliquer ou rejouer à la place du joueur | **exclu** |
| Modifier ou envoyer des paquets, lire ou écrire la mémoire du jeu | **exclu** |

## Caveats

- **Conditions d'utilisation** : SWEX, SWOP, SWARFARM et SWGT s'en servent depuis des années sans
  vague de bannissements trouvée ; SW Lens se dit « pas contre les règles », mais c'est le vendeur
  qui le dit. Aucun texte Com2uS ne vise SWEX par son nom.
- **Où tu joues** décide de tout le reste : le mode Steam de SWEX n'existe que sous Windows ; sur
  Android, il faut le proxy du téléphone et un certificat utilisateur (Android 7+ ne l'accepte
  plus pour les applis sans root ni émulateur).
- Le JSON des évènements de drop n'a pas été relevé sur un vrai compte : à capturer avec
  `full-logger` avant d'écrire le parseur.

## Questions ouvertes

1. Sur quoi joues-tu : Steam sous Windows, Steam sous Linux (Proton), émulateur, téléphone ?
2. Le but premier : ne plus faire l'export à la main, ou un verdict en jeu sur les runes ?
3. La vision t'intéresse-t-elle pour elle-même (projet YOLO), ou seulement si le réseau ne suffit
   pas ?

## Sources

- [SWEX, dépôt](https://github.com/Xzandro/sw-exporter) : `app/proxy/SWProxy.js`,
  `app/plugins/profile-export.js`, `app/plugins/live-sync.js` ;
  [v1.1.0](https://github.com/Xzandro/sw-exporter/releases/tag/v1.1.0)
- [SWLens, guide Connect](https://www.swlens.io/guides/swlens-connect),
  [guide client](https://www.swlens.io/guides/swlens-client),
  [Rune Lens](https://www.swlens.io/guides/rune-lens), [FAQ](https://www.swlens.io/faq),
  [tarifs](https://www.swlens.io/pricing) (403 en lecture automatique, vus en extraits)
- [Rune Lens, wiki Fandom](https://summonerswar.fandom.com/wiki/Rune_Lens)
- [swlens-beyond](https://github.com/djluis48/swlens-beyond)
- [Conditions Hive/Com2uS](https://terms.withhive.com/terms/policy/view/M1062/T1) : logiciels
  tiers, « automated access », rétro-ingénierie
- Forum Com2uS : [programme non autorisé](https://forum.com2us.com/forum/main-forum/summoner-s-war/bugs-and-issues/1181077-game-restriction-unauthorized-program),
  [« auto » et « macro »](https://forum.com2us.com/forum/main-forum/summoner-s-war/general-ab/827737-read-the-whole-thing)
