# Optimiseur de runes V1

**Goal:** une CLI Rust qui lit l'export SWEX et un `criteres.toml`, puis rune automatiquement un
groupe de monstres (mode glouton ou équilibré, speed tune compris) et affiche le résultat.

Décisions : [README](../../README.md), [périmètre](../perimetre.md), [score](../score.md),
[export](../donnees-export.md), [leads](../leads.md), vocabulaire dans [CONTEXT.md](../../CONTEXT.md).

## Global Constraints

- Une seule crate, avec la lib dans `src/lib.rs` et le binaire `swrayon` dans `src/main.rs`. Rust stable, édition 2024.
- Dépendances autorisées : `serde` (derive), `serde_json`, `toml`, `rayon`, et `ureq` pour le
  seul bestiaire. Toute autre dépendance se demande d'abord.
- Identifiants du code en anglais. Messages et sortie de la CLI en français, avec les termes de
  `CONTEXT.md` (Monstre, Build, Critères, Donneur, Coût de retrait…).
- `session_key` n'est jamais modélisé ni lu : les structs serde ne déclarent que les champs utiles.
- `data/` n'est jamais commité. Les tests utilisent des fixtures dans `tests/fixtures/`. Les tests
  sur le vrai export sont `#[ignore]` et lisent `data/*.json` s'il existe.
- Pas de `unwrap()` sur une entrée utilisateur (fichier absent, TOML invalide, nom inconnu) : un
  message d'erreur clair et un code de sortie 1.
- Chaque raccourci assumé porte un commentaire `// ponytail:` qui nomme sa limite.
- `cargo test` et `cargo clippy -- -D warnings` passent à la fin de chaque tâche.
- Les ids d'effet de rune sont 1 HP, 2 HP%, 3 ATK, 4 ATK%, 5 DEF, 6 DEF%, 8 SPD, 9 CR, 10 CD,
  11 RES, 12 ACC.

---

### Task 1: Crate et lecture de l'export

**Files:** `Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/export.rs`, `tests/fixtures/mini_export.json`, `tests/export.rs`

Crée la crate et un `export::load(path) -> Result<Account, String>`. `Account` contient des
`monsters: Vec<Monster>` et des `runes: Vec<Rune>` : toutes les runes, libres (`runes[]`) et
équipées (`unit_list[].runes[]`), dans une seule liste.

- `Monster` : `unit_id`, `master_id` (`unit_master_id`), `level`, `stars` (`class`), `element`
  (`attribute`), et les stats de base : PV = `con` × 15, `atk`, `def`, `spd`,
  `critical_rate`, `critical_damage`, `resist`, `accuracy`. S'y ajoutent les **stats fixes des
  artefacts équipés**, lues uniquement dans `artifacts[].pri_effect[0..2]` (100 → PV,
  101 → ATK, 102 → DEF).
- `Rune` : `id`, `slot`, `set_id`, `stars` = `class % 10`, `upgrade`, `main` (`pri_eff`),
  `innate` (`prefix_eff`, ignoré si le type vaut 0), et `subs`. Chaque sub de `sec_eff`
  (`[type, valeur, gemme, meule]`) donne une valeur égale à valeur + meule, plus un booléen
  `gem`. Le champ `owner: Option<u64>` vaut `occupied_id` quand `occupied_type == 1`.
- Ignore tout le reste : RTA, Siege, reliques, verrous, craft.

La fixture contient 2 monstres (l'un avec 6 runes et 1 artefact) et 3 runes libres, dont une à +9.

**Done when:** `tests/export.rs` vérifie les stats de base, le propriétaire des runes, la valeur
d'une sub meulée et le PV fixe d'un artefact. Un test `#[ignore]` sur le vrai export compte
133 monstres et 2 157 runes.

### Task 2: Bestiaire SWARFARM

**Files:** `src/bestiary.rs`, `src/main.rs`, `tests/fixtures/mini_bestiary.json`, `tests/bestiary.rs`

La commande `swrayon bestiaire` parcourt les pages de `https://swarfarm.com/api/v2/monsters/`
(suivre `next` jusqu'au bout) avec `ureq`, puis écrit `data/bestiary.json`. Pour chaque monstre,
le cache garde : `com2us_id`, `name`, `element` et le lead (`stat`, `amount`, `area`,
`element`), en résolvant le lead via `/api/v2/leader-skills/` s'il n'est donné que par son id.
Commence par vérifier les noms de champs réels sur une page de l'API.

`Bestiary::load(path)` lit le cache. `Bestiary::name(master_id)` et `Bestiary::lead(master_id)`
servent les tâches 5 et 6. `Bestiary::find(name)` renvoie les `master_id` dont le nom correspond,
sans tenir compte de la casse. Si le cache manque, le message dit de lancer
`swrayon bestiaire`.

**Done when:** `tests/bestiary.rs` charge la fixture et résout nom, lead et `find`. Lancée à la
main, la commande écrit un cache où l'on retrouve les leads de Lushen et de Bella.

### Task 3: Stats, score et vitesse de combat

**Files:** `src/stats.rs`, `tests/stats.rs`

Des fonctions pures, à partir d'un `Monster` et de 6 `Rune` (types de la tâche 1).

- **Projection +15** : si `upgrade < 15`, la main stat prend sa valeur +15. Pour 6★ : PV 2448,
  PV% 63, ATK 160, ATK% 63, DEF 160, DEF% 63, SPD 42, CR 58, CD 80, RES 64, ACC 64. Pour 5★ :
  2088, 51, 135, 51, 135, 51, 39, 47, 65, 51, 51. En dessous de 5★, pas de projection. Les runes
  anciennes utilisent la même table (`// ponytail:` léger écart sur leur main stat).
- **Sets** : un set s'active par paires ou par 4 pièces. Les bonus de fiche sont Energy (1) PV +15 %,
  Guard (2) DEF +15 %, Blade (4) CR +12, Focus (6) ACC +20, Endure (7) RES +20 (2 pièces), et
  Swift (3) SPD +25 % de la base, Rage (5) CD +40, Fatal (8) ATK +35 % (4 pièces). Despair (10),
  Vampire (11) et Violent (13) font 4 pièces sans bonus de fiche ; les autres sets font 2 pièces
  sans bonus de fiche. Les bonus d'équipe de Fight, Determination, Enhance, Accuracy et Tolerance
  sont ignorés (`// ponytail:`). Intangible (25) ne complète aucun set (`// ponytail:` pas de
  joker).
- **`fiche_stats`** : PV, ATK et DEF valent base × (1 + Σ% + set%) + Σ fixes + artefacts. Les
  autres stats s'additionnent à la base. Tout est en `f64` et s'affiche arrondi.
- **`combat_speed(base_spd, flat_spd, swift, lead_pct)`** = base × (1 + 0,25 si swift + lead) +
  fixes. **`ticks(speed)`** = `ceil(100 / (0.07 × speed))`. **`min_speed_for_ticks(n)`** renvoie
  la plus petite vitesse entière qui donne au plus n ticks (5 → 286, 6 → 239).
- **`score`** : Σ poids × rolls, où rolls = (fiche − base) ÷ roll (SPD 6, CR 6, CD 7, RES/ACC 8).
  PV, ATK et DEF se mesurent en % de la base ÷ 8. Les clés de poids sont `HP`, `ATK`, `DEF`,
  `SPD`, `CR`, `CD`, `RES`, `ACC`. Une stat sans poids compte zéro.
- **`efficiency`** : la somme des rolls pondérés des subs, divisée par le maximum par rune
  (poids le plus fort × 5 + les trois suivants × 1, parmi les stats autres que la main stat).

**Done when:** `tests/stats.rs` couvre un build Swift avec un lead SPD de 24 %, les paliers 286 et
239, la projection d'une rune +12, un build Violent sans bonus de fiche, et un roll max de RES qui
compte zéro sur un monstre sans poids RES.

### Task 4: Recherche du meilleur build pour un monstre

**Files:** `src/search.rs`, `tests/search.rs`

`search::best_build(monster, pool: &[&Rune], criteria: &Criteria) -> SearchOutcome`.
`Criteria` réunit `sets` (combinaisons acceptées, chacune une liste de noms de set ; vide = tout
accepter), les main stats autorisées en slots 2, 4 et 6, `min` et `max` (sur les stats de fiche ;
`SPD` porte sur la vitesse de combat quand un lead s'applique, transmis dans `Criteria`
par `lead_spd_pct`), et `weights`. `SearchOutcome` vaut soit `Found { runes: [RuneId; 6], score }`,
soit `Impossible { blocking: Vec<(stat, demandé, max atteignable)> }`.

Méthode exacte, en branch & bound :
1. Filtrer chaque slot par main stat.
2. Trier chaque slot par contribution de score décroissante.
3. Calculer pour chaque stat sous contrainte et pour le score une borne haute du reste (somme des
   meilleurs par slot restant), et élaguer dès que le score ne peut plus battre le meilleur
   trouvé ou qu'un minimum devient inatteignable.
4. Vérifier les sets sur les feuilles.

Parallélise avec rayon sur les deux premiers slots explorés : le meilleur score se partage via
un `AtomicU64` (bits du `f64`). En cas d'`Impossible`, relance la recherche une fois par minimum
violé, avec ce minimum comme score et sans les autres minimums, pour donner la vraie valeur max
atteignable.

**Done when:** sur une fixture de 3 à 4 runes par slot, `tests/search.rs` confirme que le
résultat égale une recherche exhaustive naïve écrite dans le test, que le set est respecté et
qu'`Impossible` donne la bonne valeur max. Un test `#[ignore]` sur le vrai export (+12 et
plus, Violent/Will, SPD en slot 2) finit en moins de 5 s et affiche son temps. S'il dépasse,
l'implémenteur le signale au lieu d'ajouter une heuristique.

### Task 5: Critères TOML, mode glouton et speed tune

**Files:** `src/config.rs`, `src/assign.rs`, `src/main.rs`, `tests/fixtures/criteres.toml`, `tests/assign.rs`

`swrayon run <criteres.toml> [--export <fichier>]` charge l'export (par défaut, le seul `.json`
de `data/` hors `bestiary.json`), le bestiaire et les critères. Le format est imposé :

```toml
seuil_amelioration = 12          # optionnel, 12 par défaut
mode = "glouton"                 # ou "equilibre"
exclus = ["Veromos"]

[[monstre]]
nom = "Lushen"
unit_id = 123456                 # optionnel, seulement en cas de doublon
priorite = 1
sets = [["Violent", "Will"], ["Swift", "Will"]]
slot2 = ["ATK%", "SPD"]
slot4 = ["CD"]
slot6 = ["ATK%"]
min = { SPD = 200, CR = 85 }
max = { SPD = 250 }
poids = { SPD = 3, CD = 1, ATK = 1 }
ticks_max = 6

[[equipe]]
nom = "giants"
contenu = "dungeon"              # dungeon | arene | guilde | general
lead = "Lushen"
membres = ["Lushen", "Bella"]
speed_tune = ["Bella >= Lushen + 3"]
```

- Un nom se résout via `Bestiary::find` puis la liste des monstres du compte. Plusieurs
  correspondances sans `unit_id` → erreur qui liste `unit_id`, élément, niveau et étoiles.
- Une contrainte de speed tune suit `^(.+?) >= (.+?)(?: \+ (\d+))?$`.
- Le pool : toutes les runes avec `upgrade >= seuil_amelioration`, moins celles des monstres
  exclus.
- Le lead : il s'applique à un membre si sa zone vaut `General`, si elle correspond au contenu
  (`Dungeon`/`dungeon`, `Arena`/`arene`, `Guild`/`guilde`), ou si c'est `Element` et que
  l'élément du membre correspond. Seul un lead SPD touche la vitesse de combat : dans le cache,
  `lead.stat == "Attack Speed"`. Le cache stocke l'élément par son nom, et l'export par un nombre :
  1 Water, 2 Fire, 3 Wind, 4 Light, 5 Dark.
- `assign::greedy` traite les monstres par `priorite` croissante, puis appelle `best_build` sur
  les runes restantes. `ticks_max` devient un minimum de vitesse de combat
  (`min_speed_for_ticks`). Chaque contrainte de speed tune dont l'autre monstre est déjà runé
  devient un min ou un max de vitesse de combat ; celles dont l'autre côté n'est pas encore
  runé attendent. Un monstre `Impossible` garde ses runes actuelles, qui sortent du pool.
- Le résultat (`Assignment`, par monstre : build ou `Impossible`) sert les tâches 6 et 7.

**Done when:** `tests/assign.rs` vérifie sur fixtures que le monstre prioritaire a la meilleure
rune contestée, qu'une contrainte « B >= A + 3 » tient sur la vitesse de combat avec le lead, qu'un
monstre exclu garde ses runes, et qu'un nom en double sans `unit_id` donne l'erreur attendue.

### Task 6: Affichage du résultat

**Files:** `src/report.rs`, `src/main.rs`, `tests/report.rs`

Après `assign`, la CLI affiche par monstre :
- son nom ;
- ses 6 runes (slot, set, main stat, « déjà en place » ou « pris sur <nom> » / « libre ») ;
- ses stats de fiche, sa vitesse de combat et ses ticks ;
- son score et son efficacité ;
- son **coût de retrait** ;
- pour chaque rune, une suggestion de meule et de gemme.

Elle affiche ensuite la liste des **donneurs** : les monstres hors groupe dont une rune est prise,
avec le nombre de runes prises. Un monstre `Impossible` affiche « SPD ≥ 287 demandé, 279 max ».
Le même contenu est écrit dans `resultat.json`, à côté du TOML.

- **Coût de retrait** d'un monstre : la somme des coûts de ses runes actuelles qu'il perd, plus
  celle des runes qu'il prend à un donneur. Une rune qui passe d'un monstre du groupe à un autre
  ne compte qu'une fois, chez celui qui la perd. Coût par étoiles : 1★ 1 000, 2★ 2 500,
  3★ 5 000, 4★ 10 000, 5★ 25 000, 6★ 50 000 (`// ponytail:` table à vérifier en jeu).
- **Meule** (légendaire, PV/ATK/DEF/SPD seulement : PV% 10, ATK% 10, DEF% 10, SPD 5, PV 550,
  ATK 30, DEF 30) : la sub qui gagne le plus de score avec ce qui reste de marge de meule.
  **Gemme** (légendaire : PV% 13, ATK% 13, DEF% 13, SPD 10, CR 9, CD 10, RES 11, ACC 11, PV 580,
  ATK 40, DEF 40) : elle remplace la sub qui gagne le plus de score, ni la main stat ni une stat
  déjà présente, et seulement la sub déjà gemmée si la rune en a une. Si rien ne gagne, la
  suggestion est omise. `// ponytail:` les valeurs max sont à vérifier en jeu, et l'inventaire
  n'est pas regardé.

**Done when:** `tests/report.rs` vérifie le coût de retrait d'un cas avec un donneur et un
échange interne au groupe, la suggestion de gemme sur une sub sans poids, et la ligne
`Impossible`. `swrayon run` sur le vrai export affiche un résultat lisible.

### Task 7: Mode équilibré

**Files:** `src/assign.rs`, `tests/assign.rs`

`assign::balance` part du résultat de `greedy`. Le **score relatif** d'un monstre est son score
divisé par celui de `best_build` sur le pool complet, seul. L'objectif est la somme de
(N − priorité + 1) × score relatif. Tant qu'un passage améliore l'objectif (100 passages au plus),
on tente pour chaque paire de monstres et chaque slot l'échange de leurs runes, puis le
remplacement d'une rune par une rune libre du pool. Un mouvement n'est gardé que si les deux
builds respectent encore leurs critères et les speed tunes. `// ponytail:` recherche locale, pas
d'optimum global. `mode = "equilibre"` dans le TOML l'active.

**Done when:** `tests/assign.rs` montre un cas où le glouton laisse le monstre n°2 à un score
relatif bas, et où `balance` relève l'objectif sans casser aucun critère. Sur ce cas, le
glouton reste inchangé quand le mode est `glouton`.
