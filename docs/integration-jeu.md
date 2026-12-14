# Intégration au jeu, façon SW Lens

[← README](../README.md)

> Statut : **cadrée** le 2026-12-14. Transport codé le même jour : plugin
> [`swex-plugin/swrayon-live.js`](../swex-plugin/swrayon-live.js) et `cargo live` (voir « Mise en
> route »). But : SW Lens en mieux et gratuit. On rune
> ses équipes et on trie ses runes en temps réel, sur un compte toujours à jour, sans OCR et sans
> team builder payant.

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

- **Windows seulement** : comme le mode Steam de SWEX. Un joueur Mac ou Linux n'est pas couvert.
- **Exe non signé** : Windows SmartScreen avertit au premier lancement ; un certificat de
  signature coûte de l'ordre de centaines d'euros par an (prix indicatif, non vérifié).
- **Conditions d'utilisation** : SWEX, SWOP, SWARFARM et SWGT s'en servent depuis des années sans
  vague de bannissements trouvée ; SW Lens se dit « pas contre les règles », mais c'est le vendeur
  qui le dit. Aucun texte Com2uS ne vise SWEX par son nom.
- **Où tu joues** décide de tout le reste : le mode Steam de SWEX n'existe que sous Windows ; sur
  Android, il faut le proxy du téléphone et un certificat utilisateur (Android 7+ ne l'accepte
  plus pour les applis sans root ni émulateur).
- Le JSON des évènements de drop n'a pas été relevé sur un vrai compte : à capturer avec
  `full-logger` avant d'écrire le parseur.

## Choix retenus

| Sujet | Choix | Pourquoi |
|---|---|---|
| Cible | ★ **tout chez le joueur**, sur son PC de jeu : SWEX + plugin, puis swrayon (récepteur, moteur, GUI) dans une seule appli Windows native. Aucune machine tierce | « en prod », personne ne dépend de la machine de dev ; les données du compte ne quittent pas le PC ; pas de serveur à payer ([GUI web : écartée](piste-gui-web.md)) |
| Jeu | Steam sous **Windows**, SWEX y tourne ([SWEX sur `dev` : écarté](piste-swex-sur-dev.md)) | mode Steam de SWEX : `hosts` et certificat, Windows seulement |
| Canal | ★ plugin SWEX (option A) | les drops, montées, ventes et équipements arrivent exacts ; zéro OCR |
| Lien plugin → swrayon | ★ le plugin envoie chaque évènement en **POST HTTP** à `http://127.0.0.1:7777/event` par défaut, et le profil complet à chaque `HubUserLogin` ; il garde aussi un journal JSONL local | même chemin pour tous ; l'URL se règle dans SWEX |
| Pendant le dev | l'URL du plugin pointe vers `http://dev:7777/event` (Tailscale) et `cargo live --listen 0.0.0.0:7777` tourne sur `dev` | développer sous NixOS sur le flux réel, sans livrer d'exe à chaque essai |
| Récepteur | `swrayon live` ajoute chaque évènement à `data/live/events.jsonl` ; plus tard intégré à la GUI | un seul chemin de lecture, sur `dev` comme chez un joueur |
| Phase 1 | **flux seul** vers la machine de dev, rien affiché près du jeu | valider le plugin, le récepteur et le parseur avant de livrer un exe Windows |
| Jeton | le plugin retire `session_key` avant d'écrire | règle du dépôt : le jeton ne sort jamais |
| État du compte | swrayon tient l'export en mémoire et lui applique chaque évènement ; resynchronisation complète au login | l'optimiseur, `coherence` et le simulateur travaillent toujours sur le compte réel |
| Affichage | ★ d'abord un onglet « Live » de la GUI egui, à côté du jeu ou sur un 2ᵉ écran ; overlay transparent plus tard (option B) | l'overlay demande le placement selon la résolution : gain faible au départ |
| Vision | repoussée (option C) ; si elle se fait, c'est une **reconnaissance parmi les runes connues**, pas de l'OCR | le flux réseau couvre drops et montées ; la liste de tri de la GUI couvre l'inventaire |
| Livraison Windows | ★ exe construit par **GitHub Actions** (runner `windows-latest`) à chaque tag, publié dans les Releases avec le plugin ; compilation croisée depuis NixOS (`x86_64-pc-windows-gnu`) pour tes propres essais | les joueurs téléchargent, rien à compiler ; dépendances portables (rayon, eframe, rfd, ureq, tiny_http) |

## Ce que l'onglet Live fait de plus que SW Lens

1. **Verdict de chaque rune qui tombe ou qu'on monte**, en moins d'une seconde : celui de
   `coherence`, plus **« améliore le build de X de n rolls »** pour les monstres des critères.
   SW Lens note une rune dans l'absolu ; swrayon la note pour tes équipes.
2. **Runer une équipe en direct** : après l'optimisation, la liste des déplacements se coche toute
   seule à chaque `EquipRune` / `UnequipRune`, et l'on voit ce qui reste à faire.
3. **Tri** : la liste vendre / gemmer / meuler de `coherence` se met à jour à chaque vente, gemme
   ou meule, sans nouvel export.
4. **Team builder gratuit** : c'est déjà l'optimiseur et le simulateur de swrayon, désormais sur
   des données fraîches.

## Avant de coder

- Capturer de vrais évènements : sur le PC de jeu, activer le plugin `full-logger` de SWEX, faire
  un run de donjon, monter une rune, en vendre une, en équiper une, gemmer et meuler, puis copier
  le journal dans `data/` (ignoré par git). Le parseur s'écrit sur ces échantillons.
- Vérifier qu'ouvrir une rune dans l'inventaire n'envoie aucune requête (même journal).
- Sur `dev`, autoriser le port du récepteur sur `tailscale0` seulement
  (`networking.firewall.interfaces.tailscale0.allowedTCPPorts`), pas sur le LAN.

## Mise en route (phase 1)

Pendant le dev, le flux va du PC de jeu à `dev`. Chez un joueur, tout reste en `127.0.0.1`
(défaut du plugin et de `cargo live`) : seules les étapes Windows comptent.

Sur `dev` (NixOS) :

1. Ouvrir le port sur Tailscale seulement :
   `networking.firewall.interfaces.tailscale0.allowedTCPPorts = [ 7777 ];` puis rebuild.
2. `cargo live --listen 0.0.0.0:7777` : écoute toutes les interfaces (le pare-feu ne laisse
   passer que Tailscale), écrit dans `data/live/` (ignoré par git). Chaque
   évènement reçu s'affiche par son nom.

Sur `sneaxiii` (Windows, jeu) :

1. Copier `swex-plugin/swrayon-live.js` dans le dossier `plugins` du dossier de fichiers de SWEX
   (Settings → Files path), redémarrer SWEX.
2. Dans Settings → Plugins → SwrayonLive, remplacer l'URL par `http://dev:7777/event` (nom
   MagicDNS) ; le défaut `http://127.0.0.1:7777/event` vise un swrayon sur le même PC.
3. Lancer le proxy en mode Steam, se connecter au jeu.

Ce qui arrive dans `data/live/` :

- `events.jsonl` : une ligne `{ts, command, req, resp}` par échange, sans `session_key` (retiré
  par le plugin et encore par le récepteur) ; ce sont les exemples réels pour écrire le parseur ;
- `profile.json` : la réponse du dernier login, un export complet :
  `cargo coherence --export data/live/profile.json` marche tel quel.

Le plugin garde aussi `swrayon-live.jsonl` dans le dossier de fichiers de SWEX sur Windows : si
`dev` était éteint, rien n'est perdu.

## Ce que SWEX ne voit pas

SWEX ne voit que les échanges avec le serveur. L'inventaire complet arrive au login ; ensuite,
**sélectionner ou afficher une rune se passe dans le client, sans requête** (à confirmer avec
`full-logger`). Savoir quelle rune tu regardes reste donc le travail de la vision, repoussée.
Ce que le flux donne : la **dernière rune touchée** (tombée, montée, vendue, équipée, gemmée,
meulée) ; c'est elle que l'onglet Live affiche par défaut.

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
