# Meilleures runes par archétype et par slot

**Goal:** dans l'onglet Runes, une grille 10 archétypes × 6 slots qui montre les meilleures runes
de chaque case, classées sur une nouvelle **valeur espérée**, avec un détail propre de la rune
cliquée.

## Global Constraints

- Les règles de cohérence viennent de `docs/coherence-runes.md` ; ce plan y ajoute la valeur
  espérée (tâche 1), rien d'autre ne change dans les verdicts.
- Code, messages et texte de la GUI en anglais ; commentaires en français, comme le reste du dépôt.
- Aucune nouvelle dépendance. Tests d'intégration dans `tests/coherence.rs`.
- Noms partagés entre tâches : `RuneVerdict::expected: [Option<f64>; 10]` (ordre
  d'`Archetype::ALL`), `RuneVerdict::expected_in(a: Archetype) -> Option<f64>`,
  `RunesTab::selected: Option<u64>` (id de la rune cliquée), `cards::card` rendu `pub(crate)`.
- Toutes les runes entrent dans la grille, finies comme à monter ; le niveau se voit sur chaque
  rune.

---

### Task 1: Valeur espérée par archétype

**Files:** `src/coherence.rs`, `tests/coherence.rs`, `docs/coherence-runes.md`

Ajouter à `RuneVerdict` le champ `expected` et la méthode `expected_in`, sur le modèle de
`values` / `value_in`, remplis dans `judge` pour chaque archétype qui accepte la main (`None`
sinon, comme `values`).

Valeur espérée dans `a` = valeur actuelle dans `a` (le `values` existant) + l'apport espéré des
paliers restants parmi +3, +6, +9, +12 (au-dessus de +12, rien : elle vaut sa valeur), ÷ `PERFECT`.
Un palier :

- si la rune a déjà 4 subs, il monte une des subs au hasard : apport = moyenne, sur ses subs, de
  `a.contribution(stat, roll_mean(stat))` ;
- sinon il ajoute une sub : apport = moyenne de `a.contribution(stat, roll_mean(stat))` sur les
  stats absentes de la rune (ni main, ni innée, ni sub ; les 11 de `Stat`). Le palier suivant voit
  la rune avec une sub de plus, de stat inconnue : prendre cette même moyenne comme apport de la
  sub ajoutée quand on fait la moyenne sur les subs.

`roll_mean` : le roll **moyen** d'une sub 6★, milieu de sa fourchette : PV%, ATK%, DEF% 5–8 → 6,5 ;
SPD et CR 4–6 → 5 ; CD 4–7 → 5,5 ; RES et ACC 4–8 → 6 ; PV 135–375 → 255 ; ATK et DEF 10–20 → 15.
La valeur actuelle compte les vrais rolls (valeur ÷ roll max) : un roll futur compté au max
gonflerait les runes à monter face aux runes finies, que la grille compare. Une stat utile en %
compte donc ~0,8 roll par palier, une fixe ~0,2, la SPD d'un archétype lent ~−0,8, une stat hors
archétype 0.

Sous +12, la valeur espérée suppose une gemme à +12 sur la pire sub qui ne sert pas l'archétype, jamais une sub SPD
(valeur basse légendaire, règles de `gem_options`) : la sub perd sa valeur et ses montées
espérées. La gemme supposée est gardée par archétype (`RuneVerdict::expected_gems`,
`expected_gem_in`) pour l'avertissement de la GUI. Aucune meule. Pas de valeur espérée (`None`)
sous 3 subs **et** sous +9.

Dans la fiche, ajouter une ligne au tableau des décisions (« Valeur espérée », choix ci-dessus,
écarté : potentiel max, où chaque palier compte 1 roll utile) et une ligne au statut avec la date.

**Done when:** des tests montrent, pour Nuker PvE : une rune +15 a `expected == value` ; une
légendaire +0 à subs ATK%, CR, CD, SPD prend 4 rolls moyens de ces stats (~3,3 rolls) ; avec 2 subs
utiles sur 4, la moitié ; une héroïque +9 (3 subs) prend l'apport d'une nouvelle sub à +12 ; pour Nuker lent, une sub
SPD fait baisser l'espérance. `cargo test` passe.

### Task 2: Vue grille archétype × slot

**Files:** `gui/src/runes/mod.rs`, `gui/src/runes/grid.rs` (nouveau), `gui/src/runes/table.rs`

Remplacer `RunesTab::table: bool` par une vue à trois choix, Cards / Table / Grid, dans la barre
d'outils. En Grid, un réglage « Top » (1 à 10, 3 par défaut) dans la barre d'outils.

La grille : une ligne par archétype (`Archetype::ALL`, nom à gauche), une colonne par slot 1 à 6
(en-têtes « Slot 1 »…). Une case contient les runes du slot dont `expected_in(archétype)` est
`Some` (une rune sous 3 subs et sous +9 n'est donc dans aucune case), triées par valeur espérée décroissante puis `value_in` décroissante ; elle montre les N
premières en mini-cartes, puis « +k more » s'il en reste. Une rune apparaît dans chaque
archétype qui l'accepte. La grille part des lignes déjà filtrées (`tab.filters.pass`), sauf le
filtre d'archétype, qui choisit au contraire les lignes de la grille affichées (toutes s'il est
vide). Défilement horizontal et vertical.

Mini-carte (~130 px de large) : `cards::rune_icon` (qui montre déjà niveau et étoiles), le set et
la main projetée (`stats::projected_main`), la valeur espérée et la valeur actuelle en %
(« exp 81 % · now 62 % »), un avertissement visible (⚠ orange, la gemme au survol : « assumes gem
RES → SPD +7 ») quand `expected_gem_in` est `Some`, un liseré de la couleur du verdict, et une marque si la rune est équipée
(nom du monstre au survol). Cliquer une mini-carte pose `RunesTab::selected = Some(rune_id)` ;
la mini-carte sélectionnée est surlignée.

Dans la vue Table, une colonne « Expected » (valeur espérée dans l'archétype de la rune) triable ;
`SortKey::Expected` dans le menu de tri.

**Done when:** `cargo run -p swrayon-gui`, un export chargé, la vue
Grid montre les 60 cases ; une rune SPD/PV%/DEF% à main SPD en slot 2 apparaît dans plusieurs
lignes ; changer Top change le nombre de mini-cartes ; un filtre « Inventory » ou un set réduit la
grille ; `cargo clippy` sans nouvel avertissement.

### Task 3: Détail de la rune sélectionnée

**Files:** `gui/src/runes/mod.rs`, `gui/src/runes/cards.rs`, `gui/src/runes/detail.rs` (nouveau)

Quand `RunesTab::selected` est `Some`, un panneau latéral droit de l'onglet Runes (redimensionnable,
bouton de fermeture qui remet `None`) montre la rune : la carte complète existante (`cards::card`,
rendue `pub(crate)`, sans dupliquer son rendu), puis un tableau des 10 archétypes avec, pour
chacun, valeur actuelle et valeur espérée (« — » si la main l'exclut), l'archétype de la rune en
gras, trié par valeur espérée. Le panneau vit dans les trois vues ; en Cards, cliquer une carte
sélectionne aussi la rune, et en Table, cliquer une ligne. Si la rune n'existe plus (nouvel
export), le panneau se ferme.

**Done when:** dans la GUI, cliquer une mini-carte de la grille, une carte ou une ligne du tableau
ouvre le panneau avec la bonne rune et ses 10 lignes d'archétypes ; fermer le remet à zéro ;
recharger un export ne plante pas ; `cargo clippy` sans nouvel avertissement.
