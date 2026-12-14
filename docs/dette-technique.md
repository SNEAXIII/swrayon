# Dette technique

[← README](../README.md)

Ce qui est repoussé ou simplifié exprès. Dans le code, chaque raccourci porte un commentaire
`// ponytail:` qui nomme sa limite ; `/ponytail-debt` les relève. Ici, la liste vue d'ensemble,
y compris ce qui n'est pas encore codé.

## Moteur

| Raccourci | Limite | Quand y revenir |
|---|---|---|
| Artefacts intangibles ignorés ([fiche](artefacts-reliques.md)) | les 6 intangibles du compte ne sont proposés à personne | après la V1 des artefacts ; règle « un seul par monstre » |
| Intangible d'élément détecté par un `attribute` hors 1–5 (code réel inconnu) | un intangible d'élément au code différent serait proposé comme artefact normal | dès qu'un export en contient un |
| Runes anciennes : même table de projection +15 | léger écart sur leur main stat | si un build ancien sort faux |
| Sets d'équipe : seuls ceux imposés par les critères comptent (Fight) | un set d'équipe porté sans être demandé n'apporte rien : négligeable | si un build d'équipe en dépend |
| Mode priorité : complétion des vitesses d'équipe exhaustive, sur un thread | une vitesse sans issue coûte ~70^4 simulations quand plusieurs membres ne sont pas encore runés. Mesuré le 9/12/2026 sur `criteria-r5.toml` : 15,6 s sur 25 s, 8,1 milliards d'itérations, toutes pour une équipe sans ennemi ni boost, où seuls les speed tunes comptent | maintenant : sans ennemi ni boost, propager les bornes des speed tunes au lieu d'énumérer (prototypé : r5 passe à 7–9 s, sortie identique) ; sinon, propager d'abord puis énumérer dans l'ordre de la chaîne |
| Recherche : les candidats sous les minimums sont rejetés un par un | sur `criteria-gb12teshar-nb12astar.toml`, 5,4 milliards de rejets par `stats_ok` pour moins d'un million de coupures franches ; tester les minimums avant les bornes ne change rien | si une recherche devient trop longue ; index des candidats par stat contrainte, à garder exact |
| Mode équilibré : recherche locale | pas d'optimum global | si un groupe reste visiblement mal réparti |
| Mode priorité : sans solution complète, tout est parcouru avant le repli | la vérification en avance coupe un build dès qu'un suivant n'a plus de build seul, et retient les runes et artefacts en cause ; mais un conflit à plusieurs (chacun a un build, pas tous ensemble) reste exponentiel. Contrainte de kill : la borne optimiste ne coupe que l'objectif en vie dans la première vague calculée (`one_shot`), et ne dit rien si un tour y vise un ennemi déjà mort, si un ennemi y meurt au tour d'un autre que le porteur d'un passif remis à zéro par un kill, si une condition de priorité y est lue sur un ennemi mort, ou si un skill joué lit les PV actuels de la cible (` no_kill` sur les tours qui ne doivent pas tuer la rend utile) ; un échec d'ordre, de cut ou d'allié mort (vague `one_shot = false`) que nul build ne corrige se parcourt en entier. Au repli, l'équipe n'est plus simulée (ni cut ni kill) mais ses speed tunes tiennent de bout en bout, et la recherche est refaite une fois ainsi ; sans issue encore, le monstre bloqué prend son meilleur build sans regarder les suivants | si un calcul ne finit pas ; une borne de faisabilité par paire de monstres ; une borne de survie pour les vagues `one_shot = false` |
| Mode priorité : les autres équipements d'un jeu de runes s'essaient un par un, un nœud par artefact disputé à éviter (`assign::Solver::expand`) | exact, mais un jeu dont les artefacts disputés bloquent tour à tour un suivant (minimum de PV, d'ATK, de DEF ou dérivé) ouvre jusqu'à 2^d nœuds, chacun une recherche des suivants ; la sonde sans artefact disputé double la recherche d'un jeu qui échoue pour ses runes | si un calcul avec de tels minimums ralentit ; retenir l'artefact en cause dans les échecs profonds aussi |
| Contrainte de kill : mode équilibré non vérifié (`assign::optimize`) | ni son départ (`solve_priority` sans `KillCheck`) ni ses échanges ne simulent l'équipe ; le rapport dit seulement si l'étage est nettoyé | si le mode équilibré sert avec des `[[team.wave]]` |
| Contrainte de kill : les autres équipements d'un jeu de runes écartent une pièce à la fois (`assign::Solver::expand`) | un équipement qui ajoute une pièce à un équipement raté sans le dépasser en score (artefact de valeur nulle à la place de « aucun ») n'est jamais essayé, même s'il ferait tuer | si une équipe échoue alors qu'un artefact « inutile » au score l'aurait fait passer ; énumération complète des équipements (Murty) |
| Contrainte de kill : l'équipement passe par la dominance de la recherche (`assign::Solver::try_place_from`) | un artefact dont l'apport n'existe qu'au simulateur (CD sur le slot d'un passif) peut être écarté par un autre ; un jeu qui ne tue qu'avec lui n'est pas trouvé | si un étage ne passe qu'avec un tel artefact ; compter ces effets dans la dominance d'un membre d'équipe vérifiée |
| Contrainte de kill : la borne optimiste suppose les formules monotones et les kills précoces sans coût (`assign::Solver::optimistic`, `combat::simulate_bound`) | chaque stat au maximum du pool, séparément ; elle suppose chaque formule croissante en ATK, PV, DEF et SPD du lanceur et décroissante en DEF de la cible (pas vérifié formule par formule). Elle suppose aussi qu'un kill plus tôt au tour du porteur d'un passif remis à zéro par un kill (Tempest) ne lui coûte rien sur l'objectif : en vrai, un déclenchement plus tard pourrait profiter d'un DEF↓ posé entre-temps. Une coupe fausse écarterait un jeu qui tue de justesse | si un étage annoncé impossible passe en jeu ; vérifier la monotonie des formules à la lecture des skills |
| Propositions non simulées (`assign::propose`) | une proposition peut faire échouer la contrainte de kill de son équipe, même quand le build affecté la tient | si les propositions servent à choisir l'équipement d'une équipe de donjon |
| `negliger` : le build le plus modeste = poids −1 sur les 8 stats | le moins de rolls, sans savoir quelles runes les autres voudraient ; son score sort négatif au rapport | si un monstre négligé prend une rune utile |
| `negliger` : ses runes en place sont gardées d'avance si elles passent ses critères et laissent une issue à son équipe | sa vitesse fixée peut écarter une meilleure solution qui l'aurait reruné | si un monstre négligé bloque son équipe |
| Égalités départagées par l'ordre d'exploration (2e passe) | quand beaucoup de builds sont à égalité (vitesse coincée entre deux speed tunes), prouver qu'aucune branche placée avant n'en contient coûte cher : Teon en GB12, ~5 s sur 16 threads | si une team passe la minute ; une borne plus fine sur les sommes de SPD |
| Progression : un seul état global (`search::PROGRESS`) | deux calculs en même temps s'y mélangent, et les couches d'`optimize` (une par équipe en preset, en parallèle) s'écrasent : le libellé nomme l'équipe de la dernière qui a écrit | si la GUI lance plusieurs calculs à la fois, ou si on veut une barre par équipe |
| Arrêt : un seul état global (`search::STOP`), comme `PROGRESS` | deux calculs en même temps s'arrêtent ensemble ; le Stop de la GUI n'agit pas avant le début de la recherche (chargement) | si la GUI lance plusieurs calculs à la fois |
| Ctrl+C en CLI reste un arrêt brutal, sans rapport partiel | pas de dépendance pour intercepter le signal ; la limite de temps (`--time-limit`) fait l'arrêt propre | si une dépendance de signaux devient acceptable |
| Coût de retrait d'un artefact sur son rang actuel (`rank`), pas sa rareté d'origine (`natural_rank`) (`report::artifact_cost`) ([fiche](artefacts-reliques.md)) | tout artefact à +15 coûte 30 000 ; si le jeu suit la rareté d'origine, un Rare coûte 5 000 et le coût affiché est trop haut | dès qu'on retire en jeu un artefact non Legend d'origine |
| Équipe en preset : une pièce partagée par deux équipes est payée une fois (`report::build`) ([fiche](artefacts-reliques.md)) | si passer d'un preset à l'autre fait changer la pièce de monstre, chaque passage coûte (non vérifié) ; une rune qu'un membre garde dans un build et cède dans un autre (deux équipes en preset) n'est comptée nulle part, et le coût d'un monstre ne dédoublonne pas avec ses autres builds (seuls le total et les donneurs le font) | si le coût affiché d'une équipe en preset s'écarte du mana dépensé en jeu |
| Lead de raid : chaque lead de raid s'applique à la copie de chaque membre de toute équipe `raid` | un monstre dans deux équipes `raid` reçoit les leads des deux équipes sur chaque copie, et un lead hors de l'équipe de la copie compte | si deux équipes de raid en preset partagent un monstre |
| Poids `DMG` converti en poids de fiche selon l'apport d'un roll au build actuel ([fiche](ehp-degats.md)) ; un artefact vaut son gain de `DMG` sur le build actuel privé de l'artefact de son slot, un point de DMG% de relique (Conquest) son gain sur le build actuel sans relique (`search::DmgLinear`) | linéarisé au build actuel (CR monté au minimum de `cap_crit`, sinon un monstre de donjon nu ne crite pas et le CD vaut 0) : loin de lui (ATK très différente, monstre nu), le partage ATK/CD/effets d'artefact n'est plus juste, l'ATK y pèse plus que sur un build fini | si les builds DMG choisis déçoivent ; le terme dérivé exact existe encore pour `EHP`, `EHP_D` et le min `DMG`, effets d'artefacts compris |
| `DMG` ignore les dégâts des passifs (Tempest de Teshar) : l'objectif sous-estime ces monstres ; le simulateur et la contrainte de kill les comptent | un minimum `DMG` ou un poids `DMG` ne voit pas le passif | si un passif fait l'essentiel des dégâts d'un monstre d'équipe |
| Relique Conquest dans le terme additif DMG% ([fiche](artefacts-reliques.md)) | aucune source ne dit si elle multiplie à part ; écart de 1 à 1,5 % de dégâts, toujours en moins | à vérifier sur un coup réel avec une Conquest |
| Tours supposées au max et compétence de guilde à +5 %, en dur ([fiche](ehp-degats.md)) | faux sur un compte aux tours incomplètes | si le compte change |
| Dégâts : 3 % des skills non gérés (dés…) | seuil un peu pessimiste ou optimiste | si un seuil de one-shot tombe faux en jeu |
| Mode équilibré : chacun garde l'équipement du mode priorité, seules les runes s'échangent | pas d'échange d'artefacts ni de relique entre monstres | si le mode équilibré sert avec des artefacts |
| Propriété de relique (Valiant, Timeless, Primal) hors de la fiche dans la recherche | un minimum de fiche (ATK, DEF, PV) ne la voit pas ; seuls `DMG` et `EHP` la comptent | si un minimum de fiche doit compter la relique |
| Valiant, Timeless et Primal comptés en % de la base (ATK, DEF, PV) | hypothèse non vérifiée en jeu ; peut être un % de la stat totale | à vérifier sur un monstre qui en porte une |
| Dégâts en plus d'artefact (218–221) lus sur les stats de combat avec Hausse ATK, sans buffs de DEF ni de SPD | peut être faux si le jeu lit la stat sans buff | si un écart apparaît entre `DMG` et un coup réel |
| `DMG` d'un tour sans slot écrit : la première priorité du membre qui a une formule de dégâts, sans cooldown ni condition (`if def_break`) ; sans liste de priorités, pas de dégâts | un skill en cooldown ou une condition fausse en jeu compte quand même ; un tour sans slot ni liste est ignoré | si une séquence dépend d'un cooldown, ou quand le simulateur choisit les skills pour l'optimiseur |
| `DMG` : une formule refusée dans les tours (`^`, `FIXED`…) est signalée par un avertissement et le tour ne compte pas ; un tour sur un allié ne compte pas | `DMG` sous-estimé pour ce tour | si un skill de soin ou de buff fait des dégâts utiles |
| Formules sur les PV actuels : cibles à PV pleins, lanceur à PV pleins ou `low_hp` (30 par défaut), jamais entre les deux ; pas de borne tangente avec `ATTACK_CUR_HP` / `ATTACK_LOSS_HP` | un skill « plus fort à bas PV » ou « sur les PV manquants » n'est pas optimisé sur la vraie séquence ; recherche plus lente (borne du coin) | si l'optimiseur doit suivre les PV réels de la séquence (le simulateur les relit déjà avant chaque coup) |
| Borne tangente de `DMG` sur plusieurs tours : la plus petite pente de chaque stat parmi les termes (use, cible) | bornes plus lâches qu'un terme seul, donc plus de nœuds parcourus ; exactitude gardée | si la recherche ralentit sur les équipes à tours |

## Rapport

| Raccourci | Limite | Quand y revenir |
|---|---|---|
| Coût de retrait par étoiles (1 000 à 50 000) | table non vérifiée en jeu | dès qu'un chiffre semble faux |
| Gemmes : suggestions coupées | plus aucune suggestion de gemme | tâche 0e : fourchettes, valeur basse, contraintes et simulation |
| Meules : valeur max de mémoire, inventaire ignoré, tirage aléatoire non pris en compte | une meule SPD peut casser un speed tune | tâche 0e |
| Pas de liste ordonnée des déplacements | tu appliques les builds à la main | si appliquer 10 builds devient pénible |

## Tours et speed tune

| Raccourci | Limite | Quand y revenir |
|---|---|---|
| Seuls les **full boosts** (+100 %) sont simulés | pas de boost partiel, de buff de vitesse (+30 %), de retrait de barre, ni d'effets comme Leo | la prochaine étape après la GUI |
| Tick à 7 % pour tous les contenus ; pas de contenu `rta` | faux en raid (4,5 %) et en RTA (1,5 %) ; une équipe RTA ne peut pas lire son équipement à part (`world_arena_*_equip_list`). Le reste du jeu, artefacts et reliques compris, joue pareil en RTA ([fiche](artefacts-reliques.md)) | si tu tunes du raid ou de la RTA |
| Bonus de vitesse du compte fixe (15 % par défaut, réglable) | pas lu dans l'export | si la compétence change |

## Bestiaire

| Raccourci | Limite | Quand y revenir |
|---|---|---|
| Recherche linéaire sur ~3 000 monstres et ~5 400 skills | négligeable aujourd'hui | si le chargement ralentit |
| Skills : une entrée de SWARFARM de forme inattendue est écartée sans message | son monstre n'a pas de formule pour ce slot | si un skill attendu manque ; compter les rejets |

## Simulateur de combat

| Raccourci | Limite | Quand y revenir |
|---|---|---|
| Les debuffs d'un skill (brise-armure surtout) s'appliquent à la fin du skill, à 100 % : pour un multi-coups, comme posés au dernier coup | en jeu, le debuff peut tomber sur un coup du milieu et renforcer les coups suivants du même skill : dégâts du skill un peu pessimistes | si un one-shot passe en jeu alors que le simulateur dit « il manque » |
| Variance des dégâts figée au pire cas (×0,972 allié, ×1,028 ennemi), tirée de swcalc.cz | valeurs non vérifiées en jeu | si un écart apparaît entre le simulateur et un vrai run |
| Coups d'un skill sur une cible morte perdus (pas de report sur un autre ennemi) ; CD de première attaque (411) compté sur le 1er coup de chaque cible d'une AoE | dégâts sous-estimés si le jeu reporte les coups ; 411 peut être faux sur les cibles secondaires | si un run réel montre un report ou un écart sur l'AoE de Teshar |
| Coups ennemis non découpés : tous les coups ensemble sur l'allié, réductions (214, 305–309, Resolute) additives sans plancher par coup | un allié qui meurt à mi-skill ne diffère pas ; arrondi par coup ignoré | si un one-shot ennemi tombe faux en jeu |
| Buff ATK du simulateur : `50 % × (1 + (204 + 226) / 100)` tronqué ; `DMG` de l'optimiseur garde ×1,5 | `DMG` sous-estime les dégâts avec 204/226 | si l'optimiseur doit voir 204 et 226 |
| Skills des alliés joués au niveau max (dégâts et cooldown), même sous leur niveau dans l'export ; `skills_not_max` du rapport vide sans cache des skills chargé | un monstre dont un skill n'est pas au max est simulé trop fort, et la liste du rapport manque quand le TOML n'a ni skill de dégâts ni tour | si l'on veut simuler le niveau réel (option) ou charger le cache pour la liste |
| Passifs codés à la main (*Tempest* de Teshar, repli 3,7 × ATK faute de formule ; *Precision* de Shaina) | un autre passif n'est pas joué | pour chaque monstre dont le passif compte |
| Attaques groupées sans ` with` : un seul allié, le premier possible (`combat::coop`) | le Team Up d'Icaru fait venir « jusqu'à 3 alliés selon sa DEF » (seuils inconnus) ; le jeu choisit au hasard entre deux Chakram Dancers | écrire ` with` pour le pire cas ; coder les seuils d'Icaru quand on les connaît |
| Attaque groupée sur une cible morte : l'allié ne frappe rien (`Battle::attack_together`) | le jeu choisit peut-être un autre ennemi | si une vague échoue d'un coup perdu ainsi |
| « Increase Damage » (Talia S3, *Female Warrior*) additionnés et appliqués aux dégâts finaux (`engine::Boost`) | aucune source ne dit s'ils entrent dans le terme additif des dégâts infligés ; ils peuvent être un peu trop forts | à vérifier sur un coup réel |
| Attaques groupées et bonus de Talia et Sabrina absents du `DMG` de l'optimiseur | les poids et minimums `DMG` ne les voient pas ; seuls le simulateur et la contrainte de kill les comptent | si un build de jumelle déçoit alors que l'étage passe |
| Passif de Shaina : DEF↓ posée à la fin du skill et toujours réussie (`combat::effects`) | dans le jeu elle tombe à chaque attaque et peut être résistée (15 % au mieux une fois `cap_acc` tenu) ; les coups du même skill n'en profitent pas | si une vague passe ou casse de justesse avec Shaina |
| Précision des passifs : table à la main, Shaina seule (`config::passive_accuracy`) | un autre passif ou lead de précision n'allège pas `cap_acc` | quand une équipe a un autre monstre à passif de précision |
| Skills ennemis au niveau 1 | dégâts, bonus et cooldown ennemis possiblement faux | si SWARFARM donne le niveau |
| Avantage d'élément (CR, écrasé) calculé seulement pour les alliés | les coups ennemis sont toujours critiques et jamais écrasés (pire cas) | si le pire cas devient trop pessimiste |
| Relique Restore ignorée ; Resolute (réduction) lue seulement par le simulateur, hors `EHP` | pas d'effet de soin ; `EHP` ne voit pas Resolute | Restore si les soins sont simulés |
| Deux alliés à barre égale : joue celui que la séquence attend, avec un avertissement « place X left of Y » (`combat::engine`), vague par vague | deux vagues qui demandent des placements contraires passent toutes les deux, alors qu'en jeu le placement vaut pour tout l'étage ; le speed tune de l'optimiseur départage toujours par la position du TOML | si une séquence passe au simulateur et casse en jeu sur une égalité ; retenir le placement d'une vague à l'autre |

## Poids

| Raccourci | Limite | Quand y revenir |
|---|---|---|
| Poids obligatoire en `optimize` : seul `weights` compte, pas `artifact_weights` | un monstre noté sur ses seuls effets d'artefact est refusé « no weight » | si un tel monstre sert |
| Onglet Monstres, « Current build » : vitesse de combat avec le seul bonus du compte, stats de fiche sans tours ni lead (`gui/src/monsters/current.rs`) | la vitesse affichée peut différer de celle de l'équipe (lead SPD) et du « Before » du rapport | si on veut le build actuel tel que l'équipe le voit : passer par la config résolue |
| `DMG` de l'optimiseur : PV des cibles fixés pour tous les coups (`target_hp`, pleins ou `low_hp` %), sans baisse d'un coup à l'autre | CD 222/223 et formules sur les PV actuels un peu faux sur les skills à plusieurs coups ; le simulateur suit les vrais PV | si un écart optimiseur/simulateur gêne le choix des artefacts |
| Quick save à la seconde (`App::quick_save`, `gui/src/files.rs`) | deux clics dans la même seconde : la seconde copie écrase la première | si on enchaîne les quick saves |
| Quick save sans liste ni rechargement dans l'interface | une copie se rouvre par « Open… » (le TOML) ; son `-result.json` reste illisible par l'appli (`Report` ne se relit pas) | si on veut comparer ou restaurer des builds depuis l'interface |

## Intégration au jeu

Transport codé, le reste à venir ([fiche](integration-jeu.md)).

| Raccourci | Limite | Quand y revenir |
|---|---|---|
| La GUI relit `data/live/*.jsonl` en boucle au lieu de recevoir les évènements du récepteur | latence de l'ordre de la période de relecture | si le verdict au drop paraît lent |
| Rune affichée en jeu inconnue : l'onglet Live montre la dernière rune touchée | regarder une rune dans l'inventaire ne change rien dans swrayon | avec la vision |
| Onglet Live dans la GUI, pas d'overlay sur le jeu | il faut regarder à côté du jeu | quand le flux est stable ; fenêtre egui transparente, au-dessus, clic traversant |
| Pas de vision : une rune ouverte dans l'inventaire n'est pas reconnue | le tri passe par la liste de la GUI, pas par le panneau du jeu | si la liste ne suffit pas : détecteur + appariement aux runes connues |
| Dépendance à SWEX pour la capture et le déchiffrement | une mise à jour du chiffrement casse le flux jusqu'à la release SWEX suivante | jamais en propre (proxy maison écarté) |
| Le plugin envoie toutes les commandes, sans filtre (`swex-plugin/swrayon-live.js`) | flux et journal plus gros que nécessaire | une fois le parseur écrit : ne garder que les commandes utiles |
| Un seul `events.jsonl` côté `dev` et un seul `swrayon-live.jsonl` côté Windows, sans rotation | plusieurs Mo par login, fichiers sans fin | quand ils gênent : un fichier par jour |
| Un évènement que le POST n'a pas livré n'est pas renvoyé | trou dans `events.jsonl` jusqu'au prochain login (profil complet) | si le parseur suit l'état entre deux logins |
| `swrayon live` sans authentification (`src/live.rs`) | quiconque joint le port peut écrire dans `data/live/` | si le port sort de l'interface Tailscale |
| Appli de prod Windows seulement, comme le mode Steam de SWEX | un joueur Mac ou Linux n'est pas couvert | si SWEX couvre une autre plateforme |
| Exe publié non signé | avertissement SmartScreen au premier lancement | si des joueurs s'en plaignent ou si l'outil se diffuse |
