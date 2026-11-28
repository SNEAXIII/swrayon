# EHP, dégâts et donjons

**Goal:** trois stats dérivées par monstre, `DMG` (dégâts d'un skill en coup critique), `EHP` et
`EHP_D`. Elles prennent un minimum et un poids dans le score. Le donjon d'une équipe fournit les
vitesses ennemies, la cible des dégâts et la RES du boss pour le phénotype `debuffeur`.

Décisions : [docs/ehp-degats.md](../ehp-degats.md) et [docs/donjons.md](../donjons.md).
Vocabulaire : [CONTEXT.md](../../CONTEXT.md).

## Global Constraints

- Pas de nouvelle dépendance : `ureq`, `serde` et `serde_json` suffisent.
- Logique dans la lib. La GUI ne fait qu'afficher et éditer. Seule la lib a des tests.
- Un TOML sans aucun champ nouveau donne la même sortie qu'avant, octet pour octet, ligne de durée
  exclue. Avant la tâche 1, faire une copie de la sortie de `run` et d'`actuel` sur
  `data/criteres-{gb12,gb-dabord,necro-dabord,teshar-astar}.toml`, puis comparer à chaque tâche.
- Les nouveaux caches `data/skills.json` et `data/donjons.json` sont à côté de `bestiary.json`. Un
  cache absent n'est une erreur que si les critères en ont besoin. Le message dit alors de
  relancer `swrayon bestiaire`.
- Valeurs imposées :
  - tours : PV +20 %, ATK +20 %, DEF +20 %, CD +25 (points), ATK +21 % pour l'élément du
    monstre ;
  - compétence de guilde : PV, ATK et DEF +5 % ;
  - les % des tours et de la guilde portent sur la stat de base, en plus des runes ;
  - réduction par la défense : `1000 / (1140 + 3,5 × DEF)` ; défense cassée : DEF × 0,3 ;
  - DEF de la cible absente : 800 ;
  - 1 roll de stat dérivée = +8 % de sa valeur sans runes ;
  - ACC capée = RES du boss − 15 ;
  - mini-boss : PV ≥ 2,5 × la médiane des PV du trash.
- Noms dans le TOML et le rapport : `DMG`, `EHP`, `EHP_D` ; phénotype `debuffeur` ; donjon au
  format exact `<nom SWARFARM> B<étage>`, par exemple `Giant's Keep B12` ou
  `Giant's Keep (Abyss) B2`.
- Tout raccourci porte un `// ponytail:` et figure dans
  [docs/dette-technique.md](../dette-technique.md).
- `cargo test --workspace` et `cargo clippy --workspace --all-targets -- -D warnings` passent à la
  fin de chaque tâche.

---

### Task 1: Skills et donjons SWARFARM

**Files:** `src/skills.rs`, `src/dungeons.rs`, `src/lib.rs`, `src/main.rs`, `gui/src/main.rs`, `tests/skills.rs`, `tests/dungeons.rs`, `tests/fixtures/`

**`skills::Skills`** : le cache de `data/skills.json`, téléchargé depuis
`https://swarfarm.com/api/v2/skills/` (toutes les pages, sur le modèle de
`Bestiary::download`). Pour chaque skill, on garde :
- `com2us_id`, `slot`, `name` et `passive` ;
- `hits` (0 compte pour 1) ;
- le texte `multiplier_formula`, pour l'affichage ;
- les termes de `multiplier_formula_raw`, déjà décodés ;
- par niveau, les montées dont l'effet commence par `Damage` (`upgrades[].amount`).

**Évaluation d'une formule.** On évalue strictement de gauche à droite, sans priorité :
- chaque groupe se calcule de gauche à droite ;
- puis les groupes et les opérateurs seuls (`+ - * /`) s'enchaînent eux aussi de gauche à droite.

Ce mode de lecture a été vérifié sur les 3 842 formules lisibles de SWARFARM.
- **Variables gérées** : `ATK`, `ATTACK_TOT_HP`, `DEF`, `ATTACK_SPEED`, `ATTACK_LV`,
  `TARGET_TOT_HP`, `TARGET_DEF`, `TARGET_SPEED`.
- **Formule non gérée** si elle contient `^`, le marqueur `FIXED` ou une autre variable.
- **Formule non monotone** si une variable du monstre suit un `-` ou un `/`. Elle est refusée
  elle aussi : la borne de la recherche suppose des dégâts croissants.
- **API** :
  - `Skills::get(com2us_id)` ;
  - `Skill::damage_bonus(level)` : Σ des montées « Damage » jusqu'à ce niveau ;
  - `Skill::formula()` : `Result<Formula, String>` ;
  - `Formula::eval(&Vars)`.

**`dungeons::Dungeons`** : le cache de `data/donjons.json`, construit à partir de
`/api/v2/dungeons/` (catégorie `Cairos Dungeon` seulement) et de `/api/v2/levels/`.
- Les étages sans vagues sont ignorés.
- Chaque ennemi garde : nom (résolu au téléchargement grâce à la liste des monstres que
  `bestiaire` télécharge déjà), PV, DEF, SPD et RES.
- `Dungeons::floor(name)` trouve un étage par son nom au format imposé.
- `Floor::summary()` donne :
  - la SPD du trash le plus rapide (toutes les vagues sauf la dernière) ;
  - le mini-boss : le plus rapide parmi les trash au-dessus du seuil de PV, s'il y en a ;
  - le boss : l'ennemi de la dernière vague qui a le plus de PV, en excluant les noms qui
    commencent par `Tower` ; avec ses PV, sa DEF, sa SPD et sa RES.

**Téléchargement** : la commande `bestiaire` et le bouton « Mettre à jour le bestiaire » écrivent
les trois caches.

**Done when :**
- `tests/skills.rs` évalue, sur des fixtures copiées de SWARFARM :
  - Luna S3 (`7,2 × ATK + 0,15 × PV max de la cible`) ;
  - Shamann S1 (`ATK × (SPD + 90) / 45`) ;
  - la formule `{ATK}*({SPD} + {Target SPD} + 225)/60` ;
  et refuse un `FIXED` et un `^`.
- `tests/dungeons.rs` retrouve sur une fixture GB12 : trash 169, Kuhn 164, Ancient Giant 90 /
  238 620 PV / 2 208 DEF / 69 % de RES.

### Task 2: Niveaux de skill et stats dérivées

**Files:** `src/export.rs`, `src/derived.rs`, `src/lib.rs`, `tests/derived.rs`, `tests/export.rs`

**Export.** `Monster` gagne `skills: Vec<(u32, u8)>`, lu depuis `unit_list[].skills`
(`[id com2us, niveau]`).

**Nouveau module `derived`** :
- l'enum `Derived { Dmg, Ehp, EhpD }`, avec `name()` et `from_name()` sur `DMG`, `EHP` et `EHP_D` ;
- la struct `DerivedCriteria` :
  - `min: [Option<f64>; 3]` et `weights: [f64; 3]` ;
  - les % de stats de combat à ajouter à la base : PV, ATK, DEF et CD (tours + guilde + lead) ;
  - le skill de dégâts : sa `Formula`, son bonus de montées et `hits` ;
  - la cible : PV, DEF et SPD ;
  - les valeurs sans runes, pour la conversion en rolls.

**Fonctions** :
- `DerivedCriteria::values(m, fiche, combat_speed) -> [f64; 3]` :
  - stats de combat = fiche + base × % ; CD = fiche + points ;
  - `DMG = formule × (1 + montées) × hits × (1 + CD/100) × 1000 / (1140 + 3,5 × DEF cible)` ;
  - `EHP = PV × (1140 + 3,5 × DEF) / 1000`, `EHP_D` pareil avec DEF × 0,3.
- `DerivedCriteria::score(m, fiche, combat_speed)` : Σ poids × (valeur − sans runes) /
  (0,08 × sans runes).
- `DerivedCriteria::is_empty()` : aucun min ni poids.

**Done when :** `tests/derived.rs` vérifie, avec des chiffres calculés à la main :
- l'EHP et l'EHP_D d'un monstre ;
- le DMG de Luna S3 contre la cible GB12, montées comprises ;
- 1 roll de PV% seul ≈ 1 roll d'EHP.

`tests/export.rs` lit les niveaux de skill.

### Task 3: Critères : stats dérivées, donjon d'équipe, debuffeur

**Files:** `src/config.rs`, `src/search.rs` (champ de `Criteria` seulement), `src/lib.rs`, `criteres.exemple.toml`, `tests/config.rs`, `tests/fixtures/criteres.toml`

**`Criteria`** gagne `derived: DerivedCriteria` (vide par défaut).

**`MonsterEntry`** :
- `min` et `poids` acceptent `DMG`, `EHP` et `EHP_D` ; `max` les refuse ;
- nouveau champ `skill: Option<u8>` (slot) ;
- par défaut : le slot le plus haut dont le skill a une formule gérée et monotone ;
- un `skill` écrit dont la formule est refusée → erreur qui donne la raison.

**`TeamEntry`** :
- `donjon: Option<String>` :
  - remplit `ennemis` avec trash le plus rapide, mini-boss et boss, si `ennemis` est vide ;
  - sert de cible des dégâts à ses membres ;
- `cible: Option<{ pv, def }>` écrit à la main l'emporte ;
- sans donjon ni cible, ou hors équipe : DEF 800, PV 0. Si le skill tape sur `TARGET_TOT_HP`,
  `resolve` renvoie un avertissement (voir ci-dessous).

**Leads.** Le lead s'applique aussi aux PV, à l'ATK, à la DEF et au CD. Généraliser
`lead_spd_pct` en `lead_pct(lead, content, element, Fiche)`, avec les mêmes règles de zone, et
les noms SWARFARM `HP`, `Attack Power`, `Defense`, `Attack Speed`, `Critical DMG`.

**`Phenotype::Debuffeur`** (TOML `debuffeur`) :
- slot 2 SPD, slots 4 et 6 libres, runage `optimiser` ;
- pose `min ACC = RES du boss − 15` d'après le donjon de son équipe, par `tighten_min` ;
- un debuffeur sans donjon d'équipe est une erreur.

**Données.** Skills et donjons ne se chargent que si un critère en a besoin. `compute`
(`src/lib.rs`) les cherche à côté du chemin du bestiaire.

**Avertissements.** `Config` gagne `warnings: Vec<String>`. La CLI les imprime avant le rapport,
la GUI les affiche dans sa zone d'erreur, en orange.

**Done when :** `tests/config.rs` couvre :
- le skill par défaut de Shamann (S2) ;
- `donjon = "Giant's Keep B12"` → `ennemis = [169, 164, 90]` et la cible du boss ;
- un `ennemis` écrit qui l'emporte ;
- un debuffeur avec min ACC 54 ;
- `max.DMG` refusé ;
- l'aller-retour `read`/`write` des nouveaux champs.

La sortie de la CLI sur les 4 TOML de référence est inchangée.

### Task 4: Recherche sur les stats dérivées

**Files:** `src/search.rs`, `src/assign.rs`, `tests/search.rs`

L'objectif devient la part linéaire actuelle + `derived.score`. Quand `derived.is_empty()`, rien
ne change, y compris les temps de calcul.

**Bornes.** Fiche absolue = `shift` de `limits` (qui contient déjà le bonus de vitesse) +
l'écart.
- `capped` ajoute `derived.score` calculé sur les stats majorées : par stat, le max atteignable
  plafonné, comme aujourd'hui.
- `stats_ok` refuse une branche si `derived.values` sur ces mêmes stats majorées reste sous un
  minimum dérivé.
- La borne des meilleurs candidats par slot ajoute elle aussi le terme dérivé majoré.

**Dominance.** Les stats dont dépend un terme dérivé, avec un poids ou un minimum, entrent dans
la comparaison comme si elles avaient un minimum :
- `DMG` : celles de sa formule, plus le CD ;
- `EHP` et `EHP_D` : PV et DEF.

**Feuille et Intangible.** La feuille et le choix du set de l'Intangible comparent l'objectif
complet, sur la fiche absolue.

**Minimum impossible.** Un minimum dérivé impossible apparaît dans `SearchOutcome::Impossible`
avec son max atteignable, obtenu par la même relance où ce minimum devient l'objectif.

**Score affiché.** `assign` (score d'un build, `current`) passe par le même objectif. Ajouter
`search::objective(m, fiche, criteria)` et l'utiliser partout où `stats::score` reçoit des
critères.

**Done when :**
- `tests/search.rs` compare la recherche à une énumération brute sur un petit pool, pour un
  poids `EHP` seul, un poids `DMG` seul et un minimum `EHP` : même build, même objectif.
- Les 4 TOML de référence restent identiques, au temps près.

### Task 5: Rapport

**Files:** `src/report.rs`, `tests/report.rs`

- `MonsterReport` gagne les valeurs `DMG`, `EHP` et `EHP_D`, avant et après, avec le nom du
  skill de `DMG`. Elles ne figurent que pour un monstre dont un critère les utilise, pour que la
  sortie reste identique sans champ nouveau.
- Pour un debuffeur : une ligne qui donne la RES du boss et l'ACC capée, puis « capé » ou
  « manque X % ».
- Le texte CLI et `resultat.json` suivent le format des stats existantes.

**Done when :** `tests/report.rs` couvre :
- un monstre pondéré `EHP` (lignes avant/après) ;
- un debuffeur capé et un qui manque 6 % ;
- un monstre sans critère dérivé : sortie inchangée.

### Task 6: GUI

**Files:** `gui/src/monsters.rs`, `gui/src/teams.rs`, `gui/src/result.rs`, `gui/src/main.rs`

**Onglet Monstres** :
- la grille des stats gagne les lignes `DMG`, `EHP` et `EHP_D`, avec `min` et `poids` (pas de
  `max`) ;
- une liste « Skill pour DMG » : chaque skill du monstre, sa formule et ses montées lues dans
  l'export ; les passifs et les formules refusées sont grisés, avec la raison au survol ;
  l'entrée « par défaut » indique le slot choisi ;
- `debuffeur` s'ajoute à la liste des phénotypes.

**Onglet Équipes** :
- une liste « Donjon » avec tous les étages de `donjons.json`, et « aucun » ;
- deux champs facultatifs pour la cible, PV et DEF ;
- sous la liste, le résumé de l'étage : trash, mini-boss, boss, RES et ACC capée.

**Onglet Résultat** :
- les lignes dérivées dans le tableau des stats ;
- la ligne de précision du debuffeur, en vert si capé, en rouge sinon.

**Barre du haut** : les avertissements de `Config`, en orange.

**Done when :**
- la GUI compile sans warning ;
- sur ton export, ouvrir `criteres-teshar-astar.toml`, choisir GB12 et un poids `DMG` puis
  calculer montre les lignes dérivées et le donjon ;
- enregistrer réécrit `donjon`, `cible`, `skill` et les clés dérivées.

### Task 7: Nukers en DMG et mesure

**Files:** `data/criteres-teshar-astar.toml` (local, jamais commité), `docs/ehp-degats.md`, `docs/dette-technique.md`

Dans `criteres-teshar-astar.toml` :
- `donjon = "Giant's Keep B12"` sur l'équipe `gb12` et `donjon = "Necropolis B12"` sur `necro` ;
- retirer les `ennemis` écrits ;
- pour chaque `nuker` et `swift_nuker`, remplacer `ATK` et `CD` dans `poids` par `DMG = 3`, en
  gardant `CR` et `SPD`.

Lancer `run` avant et après. Noter dans la fiche le temps de calcul et les builds qui changent.
Si un calcul dépasse 5 fois son temps d'avant, le signaler sans resserrer la borne dans cette
tâche, et compléter la ligne de dette « Poids sur `EHP`, `EHP_D` et `DMG` ».

**Done when :** les temps avant et après sont dans `docs/ehp-degats.md`, et les deux variantes
du fichier tournent sans erreur.
