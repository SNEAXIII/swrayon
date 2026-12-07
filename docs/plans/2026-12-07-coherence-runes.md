# Cohérence de runes

**Goal:** juger chaque rune du compte (archétype, cohérence, valeur, verdict, gemme et meules
proposées) avec `swrayon coherence` et un onglet « Runes » de la GUI, selon
`docs/coherence-runes.md`.

## Global Constraints

- Les règles viennent de `docs/coherence-runes.md` (décisions, archétypes, tables de gemmes et
  meules) : en cas de doute, la fiche fait foi ; une règle qui n'y est pas se demande.
- Code, messages et sortie en anglais ; commentaires en français, comme le reste du dépôt.
- Aucune nouvelle dépendance. Tests d'intégration dans `tests/`, comme les autres modules.
- Ne lit que l'export : ni critères TOML, ni stock de gemmes (`rune_craft_item_list` ignorée).
- Les noms partagés entre tâches sont ceux de ce plan : module `swrayon::coherence`, fonction
  `coherence::evaluate`, types `RuneVerdict`, `Verdict`, `Archetype`, `GemTip`, `GrindTip`,
  champs `Rune::ancient`, `Account::locked`.

---

### Task 1: Runes antiques et verrouillées dans l'export

**Files:** `src/export.rs`, `tests/export.rs`, `tests/fixtures/mini_export.json`

Ajouter `Rune::ancient: bool`, vrai quand le `class` brut de la rune dépasse 10 (une antique 6★
vaut 16 ; `stars` reste `class % 10`). Lire `rune_lock_list` (liste de `{rune_id, …}`, absente
dans les vieux exports : vide par défaut) dans `Account::locked: Vec<u64>`. Mettre une rune
antique et une rune verrouillée dans la fixture, et compléter les constructions de `Rune` et
d'`Account` dans les autres tests.

**Done when:** un test lit la fixture et trouve la rune antique (`ancient`, `stars == 6`) et l'id
verrouillé dans `locked` ; `cargo test` passe.

### Task 2: Archétypes, rolls, cohérence et valeur

**Files:** `src/coherence.rs` (nouveau), `src/lib.rs`, `tests/coherence.rs` (nouveau)

Créer `Archetype`, les 10 de la fiche (Nuker PvE, Nuker rapide, Nuker lent, Scaleur PV,
Scaleur DEF, Bruiser, Tank rapide, Tank lent, Contrôle, Support), chacun avec ses stats utiles et
un drapeau « lent ». Un effet vaut des **rolls** : pour une stat en %, valeur ÷ roll max (PV%,
ATK%, DEF%, RES, ACC 8 ; SPD et CR 6 ; CD 7, les valeurs de `stats::ROLL`) ; pour une stat fixe,
valeur en % du monstre de référence (15 000 PV, 1 000 ATK, 800 DEF) puis ÷ 8. Pour un archétype,
la main des slots 2/4/6 doit être une de ses stats utiles (sinon archétype exclu ; un archétype
lent exclut une main SPD) ; la main des slots 1/3/5 ne compte pas. Rolls utiles = Σ des rolls de
l'innée et des subs sur les stats utiles, moins les rolls de SPD pour un archétype lent.
**Cohérence** = rolls utiles ÷ Σ des rolls de l'innée et des subs ; **valeur** = rolls utiles ÷ 8
(une antique peut dépasser 1). L'archétype retenu est celui de plus grande valeur, puis de plus
grande cohérence ; une rune sans archétype possible a une valeur 0.

**Done when:** des tests couvrent une rune Nuker typique (ATK% slot 6, subs CR/CD/ATK%/SPD), une
stat fixe convertie (ATK +20 = 0,25 roll), l'exclusion par la main (slot 4 CD jamais Tank), et la
SPD qui retire des rolls à un Tank lent.

### Task 3: Gemme et meules proposées, potentiel

**Files:** `src/coherence.rs`, `tests/coherence.rs`

Tables de la fiche, une seule fois dans le module : gemmes et meules légendaires (min–max), et
maximums antiques ; le minimum antique est le minimum légendaire normal. Rune **+12 ou plus**
seulement. Sur une rune antique, la gemme et les meules proposées sont antiques (`ancient: true`
dans `GemTip` et `GrindTip`, « A » devant dans l'affichage).

- **Gemme (`GemTip`, sub remplacée, nouvelle stat, gain en rolls)** : candidates = toutes les subs,
  ou seulement la sub déjà gemmée s'il y en a une. Nouvelle stat = une stat utile de l'archétype
  absente de la main, de l'innée et des autres subs (jamais SPD pour un archétype lent). Sa valeur
  est le **minimum** légendaire ; la sub remplacée perd sa valeur entière, meule et montées
  comprises. Garder le meilleur gain, proposé seulement s'il atteint **1 roll**.
- **Meules (`GrindTip`, stat, valeur, gain)** : sur chaque sub meulable (PV, PV%, ATK, ATK%, DEF,
  DEF%, SPD ; pas la SPD d'un archétype lent) **utile**, gain = minimum légendaire − meule déjà
  posée (la plus haute reste, elles ne se cumulent pas), en rolls ; proposées si gain ≥ **½ roll**,
  triées par gain. Ne pas réutiliser `report::GRIND` (valeurs max seules) : le remplacer par la
  table du module, `report::grind_suggestion` lisant le max légendaire de cette table.
- **Potentiel** : la valeur après la meilleure gemme et toutes les meules au **maximum**
  (antique pour une rune antique).

**Done when:** des tests couvrent une gemme refusée (gain < 1 roll), une gemme qui remplace la
sub hors archétype, le cas « déjà gemmée », la meule qui ne compte que l'écart avec la meule en
place, et un potentiel antique plus haut que le même calcul en normal. Les tests de `report`
passent toujours.

### Task 4: Verdicts et rang

**Files:** `src/coherence.rs`, `tests/coherence.rs`

`coherence::evaluate(account: &Account, sell: f64) -> Vec<RuneVerdict>`, `sell` = seuil de
potentiel (0,5 par défaut côté appelants). `RuneVerdict` porte l'id de la rune, l'archétype, la
cohérence, la valeur, le potentiel, le rang, le verdict, la gemme et les meules. `Verdict`, dans
cet ordre de tri :

- `Upgrade` : sous +12, et la valeur reste atteignable : en comptant chaque palier restant
  (+3, +6, +9, +12 au-dessus du niveau actuel) comme 1 roll utile, la valeur passe `sell`.
  Sinon `Sell` (ou `Replace` si équipée).
- Set de remplissage (Energy, Guard, Destroy, Seal, Fight, Determination, Enhance, Accuracy,
  Tolerance) : `Undecided`, quel que soit le reste.
- Potentiel sous `sell` : `Replace` si la rune est équipée, `Sell` sinon ; une rune de
  `Account::locked` n'est jamais `Sell` ni `Replace` : `Keep`.
- Sinon `Gem` s'il y a une gemme proposée, `Grind` s'il y a des meules, `Keep` sinon.

**Rang** : la part des runes du même slot dont la valeur est inférieure ou égale (100 % = la
meilleure de son slot), pour toutes les runes.

**Done when:** sur la fixture, chaque verdict sort au moins une fois dans des tests dédiés (une
rune de remplissage, une verrouillée sous le seuil, une équipée sous le seuil, une +6 condamnée et
une +6 encore jouable), et le rang de la meilleure rune d'un slot vaut 100 %.

### Task 5: Commande `swrayon coherence`

**Files:** `src/main.rs`, `docs/coherence-runes.md`, `README.md`

`swrayon coherence [--export <file>] [--sell <percent>]` : export par défaut comme `run`
(`swrayon::default_export`), seuil par défaut 50. Charger aussi le bestiaire (`data/bestiary.json`)
pour nommer le monstre qui porte une rune ; sans bestiaire, afficher l'`unit_id`. Imprimer d'abord
le nombre de runes par verdict, puis une ligne par rune triée par verdict puis valeur
décroissante : id, slot, set, étoiles (« A » pour antique), niveau, porteur, archétype, cohérence,
valeur, potentiel, rang, verdict, gemme (« ATK → SPD +7 »), meules (« SPD +4, ATK% +5 »). Ajouter
la commande à `USAGE`. Dans la fiche, passer le statut à « implémenté » et indiquer la commande ;
dans le README, la commande dans la liste d'usage.

**Done when:** `cargo run --release -- coherence --export data/JSON_JESSJESS.json` affiche le
résumé et les 4 541 runes sans erreur en moins de 2 s, et `--sell 60` fait passer des runes de
`Keep`/`Gem`/`Grind` à `Sell`/`Replace`.

### Task 6: Onglet « Runes » de la GUI

**Files:** `gui/src/runes.rs` (nouveau), `gui/src/main.rs`

Un onglet `Tab::Runes` (« Runes ») après « Result ». Il appelle `coherence::evaluate` sur
`App::account` (rien à afficher sans export, avec le message des autres onglets) quand l'export ou
le seuil change, pas à chaque frame. En haut : le seuil (50 % par défaut) et des filtres verdict,
slot, set, archétype, équipée ou non ; le nombre de runes affichées par verdict. Dessous, une
table défilante (une ligne par rune, mêmes colonnes que la CLI), triée comme la CLI. Réutiliser
les couleurs de `result` (vert `Keep`, orange `Gem`/`Grind`, rouge `Sell`/`Replace`, gris
`Undecided`).

**Done when:** l'onglet s'ouvre sur l'export de référence, les filtres réduisent la liste, changer
le seuil change les verdicts ; `cargo build -p swrayon-gui` sans avertissement.
