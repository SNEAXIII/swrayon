# Simulateur de combat

**Goal:** dérouler un donjon vague par vague pour une équipe (séquences écrites dans le TOML,
effets et passifs automatiques, dégâts en pire cas, crit coup par coup) et l'afficher en frise
dans un onglet « Combat » de la GUI, selon `docs/simulateur-combat.md`.

## Global Constraints

- Les règles viennent de `docs/simulateur-combat.md` (tableau « Décidé » et section « Côté code ») :
  en cas de doute, la fiche fait foi ; une règle qui n'y est pas se demande.
- Code, messages et sortie en anglais ; commentaires en français, comme le reste du dépôt.
- Aucune nouvelle dépendance. Tests d'intégration dans `tests/`, comme les autres modules.
- **L'optimiseur ne change pas** : `turns.rs` reste intact, le choix du skill `DMG`
  (`config::default_damage_slot`, `DamageSkill::new`) et les valeurs `DMG` restent les mêmes ;
  `cargo tr` passe sans toucher aux tests existants (seules les constructions de structs qui
  gagnent un champ s'adaptent).
- Un vieux cache (`data/skills.json`, `assets/dungeons.json` sans les nouveaux champs) se lit
  toujours (`serde(default)`).
- Constantes de la fiche, en un seul endroit (`src/combat/mod.rs`) : DEF↓ −70 %, ATK↑ +50 % de
  l'ATK de combat, marque +25 % de dégâts reçus, ignore DEF = DEF de la cible 0, variance alliée
  ×0,972 et ennemie ×1,028, écrasé −30 %, avantage d'élément ±15 de CR, CD de base des ennemis 50.
- Noms partagés entre tâches : module `swrayon::combat` ; types `SkillEffect`, `CombatPlan`,
  `WavePlan`, `PlannedTurn`, `Priority`, `Fighter`, `Run`, `WaveRun`, `WaveStatus`, `TurnLog`,
  `HitLog`, `Failure` ; fonctions `combat::plan`, `combat::simulate`, `combat::fighters` ;
  champs `Skill::{id, cooltime, aoe, effects}`, `Enemy::{atk, crit_bonus, skills}`,
  `TeamEntry::{tank, script, wave}` ; commande CLI `swrayon combat`.

---

### Task 1: Effets, cooldown et portée des skills

**Files:** `src/skills.rs`, `tests/skills.rs` (nouveau ou existant)

`Skill` gagne `id` (clé SWARFARM du skill, celle que listent les monstres de l'API), `cooltime:
Option<u8>`, `aoe: bool` et `effects: Vec<SkillEffect>`, tous en `serde(default)`. `SkillEffect`
garde ce que donne l'API pour chaque effet : le nom (`effect.name`, par exemple `Decrease DEF`,
`Increase ATK`, `Increase ATB`, `Decrease ATB`), `chance`, `quantity`, `single_target`, `aoe`,
`self_effect`, `all`, `on_death`, `note`. `Skills::has_effects()` est vrai si au moins un skill du
cache en a, ce qui permet de repérer un vieux cache. Ajouter `Skill::cooltime_at_max()`, qui
retire les montées « Cooltime Turn -1 ».

`Var` gagne les variables de combat : `TARGET_CUR_HP_RATE`, `ATTACK_CUR_HP_RATE`, `TARGET_CUR_HP`,
`ATTACK_CUR_HP` et `ATTACK_LOSS_HP` (taux en fraction de 0 à 1 ; Teshar S2 vaut
`{ATK}*(4.0*{Target Current HP %} + 5.0)`, vérifier sur 2 ou 3 skills que la fraction donne des
ordres de grandeur sensés). `Vars` les porte. `Formula::uses_combat_vars()` dit si la formule en
utilise une : `DamageSkill::new` et `default_damage_slot` refusent une telle formule, comme
aujourd'hui, pour que l'optimiseur reste identique.

**Done when:** un test désérialise un skill au format de l'API (effets compris) et un vieux skill
sans ces champs ; la formule de Teshar S2 se lit, s'évalue avec un taux de PV et reste refusée par
`DamageSkill::new` ; `cargo tr` passe.

**Departures:** `SkillEffect::{chance, quantity}` en `Option<f64>` (lit l'API `effect: {name}` et le cache à plat) ; `Var::is_combat()`, `Vars::{target_cur_hp_rate, attack_cur_hp_rate, target_cur_hp, attack_cur_hp, attack_loss_hp}` ; `cooltime_at_max` ne descend pas sous 1 ; le test existant `refuses_unknown_and_non_monotone` prend `DIE_RATE` comme variable inconnue (`ATTACK_CUR_HP` est désormais connue). Cache `data/skills.json` rafraîchi (5 416 skills, effets compris).

### Task 2: ATK et skills des ennemis

**Files:** `src/dungeons.rs`, `src/bestiary.rs`, `src/lib.rs`, `assets/dungeons.json`, `tests/dungeons.rs`

`Enemy` gagne `atk`, `crit_bonus` (depuis `/api/v2/levels/`) et `skills: Vec<u32>`, les ids com2us
de ses skills, en `serde(default)`. Pour remplir `skills` : `Bestiary::download` renvoie aussi les
clés SWARFARM des skills de chaque monstre (dans `Names` ou à côté), `Dungeons::download` reçoit
les `Skills` téléchargés et traduit clé → `com2us_id` avec `Skill::id`.
`refresh_bundled_dungeons` télécharge donc aussi les skills. Régénérer `assets/dungeons.json`
avec `cargo run -- dungeons` (réseau requis) et le commiter ; Rift Raid R5, écrit à la main, reste
tel quel.

**Done when:** un test sur `Dungeons::bundled()` trouve, en GB12 vague 2, Kuhn avec `atk > 0` et
des `skills` non vides ; un vieux `dungeons.json` sans ces champs se lit encore.

**Departures:** `Enemy::crit_bonus` en `i32` (SWARFARM donne des valeurs négatives) ; `Enemy` dérive `Default` ; les clés de skills des monstres vont dans `bestiary::MonsterSkills` (`HashMap<u32, Vec<u32>>`), et `Bestiary::download()` renvoie `(Bestiary, Names, MonsterSkills)` ; `Dungeons::download(names, monster_skills, skills)` ; une clé de skill sans correspondance est ignorée. Kuhn GB12 : ATK 9 394, skills [2401, 2406, 2411].

### Task 3: Séquences et listes de priorités dans le TOML

**Files:** `src/config.rs`, `src/combat/mod.rs` (nouveau), `src/combat/plan.rs` (nouveau), `src/lib.rs`, `tests/combat_plan.rs` (nouveau)

`TeamEntry` gagne `tank: Option<String>`, `script: BTreeMap<String, Vec<String>>` et
`wave: Vec<WaveEntry>` (`wave` : numéro à partir de 1 ; `one_shot`, vrai par défaut ; `turns`), le
tout omis à l'écriture quand c'est vide, comme les autres champs. Pas de changement à
`config::Team` ni à l'optimiseur.

`combat::plan(entry, floor, members)` résout tout ça en `CombatPlan` : l'encaisseur, une
`Vec<Priority>` par membre, et un `WavePlan` par vague (sans séquence : `None`). Syntaxe imposée :

- tour de séquence : `<Monstre> [S1-S4] -> <Cible>` ; skill absent = liste de priorités ;
- entrée de priorité : `S<n> [-> <Cible>] [if def_break | if !def_break]` (la condition porte sur
  la cible) ;
- cible : un membre de l'équipe (`Teon S2 -> Teshar`) ou un ennemi de la vague par son nom,
  numéroté de gauche à droite à partir de 1 quand il y en a plusieurs (`Golem 2`, et `Golem` seul est
  refusé s'il est ambigu).

Une erreur nomme l'équipe, la vague et l'entrée : monstre hors de l'équipe, skill absent, cible
inconnue ou ambiguë, vague hors de l'étage. L'objectif de chaque vague va dans le `WavePlan` : le
boss (dernière vague) ou le mini-boss de `Floor::summary()` s'il est dans la vague, sinon tous les
ennemis.

**Done when:** les tests lisent l'exemple TOML de la fiche contre GB12 (objectif de la vague 2 :
Kuhn ; `Golem 2` résolu ; `Golem` refusé avec un message clair) ; un TOML sans ces champs s'écrit
et se relit à l'identique.

**Departures:** `combat::plan(entry: &TeamEntry, floor: Option<&Floor>, members: &[String]) -> Result<CombatPlan, String>` (noms insensibles à la casse ; sans étage, aucune vague). `CombatPlan { tank: Option<usize>, priorities: Vec<Vec<Priority>>, waves: Vec<WavePlan> }` (une `WavePlan` par vague de l'étage) ; `WavePlan { wave, one_shot, objective: Vec<usize>, sequence: Option<Vec<PlannedTurn>> }` ; `PlannedTurn { actor, slot: Option<u8>, target: Target }` ; `Target::{Ally(usize), Enemy(usize)}` ; `Priority { slot, target: Option<PriorityTarget>, condition: Option<Condition> }` ; `Condition::{DefBreak, NoDefBreak}`. **Une cible ennemie de liste de priorités reste un nom** (`PriorityTarget::Enemy { name, number }`), vérifié seulement sur l'étage : le moteur (tâche 4) la résout vague par vague. « Skill absent » = slot hors S1-S4 (le plan n'a pas les skills : au moteur de refuser un slot que le monstre n'a pas). Constantes dans `combat/mod.rs` : `DEF_BREAK`, `ATK_UP`, `MARK`, `IGNORE_DEF`, `ALLY_VARIANCE`, `ENEMY_VARIANCE`, `GLANCING`, `ELEMENT_CR`, `ENEMY_BASE_CD`. Tests sur `tests/fixtures/mini_donjons.json`.

### Task 4: Moteur de tours du combat

**Files:** `src/combat/engine.rs` (nouveau), `src/combat/mod.rs`, `tests/combat_engine.rs` (nouveau)

Créer `Fighter` (nom, position, élément, PV max et actuels, ATK, DEF, vitesse de combat, CR avec
le lead, CD avec les tours, ses skills `(Skill, niveau)`) et `combat::simulate(plan, allies:
&[Fighter], floor) -> Run`. Ce que fait cette tâche : la boucle de ticks (mêmes règles et mêmes
égalités que `turns.rs`, barres en entiers, surplus perdu), le passage d'une vague à l'autre (les
barres repartent de 0, les PV et les cooldowns restent), la consommation de la séquence, les
cooldowns et les morts. Pas encore de dégâts : ici, un skill ne fait que consommer son tour.

- **Cooldown** (`cooltime_at_max`) : un skill utilisé au tour *t* redevient disponible au tour
  *t + cooltime* de ce monstre.
- **Ordre** : à chaque tour allié, l'entrée suivante de la séquence doit nommer ce monstre, sinon
  `Failure::OrderMismatch` (« expected Teshar, Luna plays »).
- **Vague `one_shot`** : un tour ennemi avant l'objectif donne `Failure::Cut`.
- **Fin de séquence** avant l'objectif : `Failure::Missing`, avec les PV restants de l'objectif.
- **Vague sans séquence** : `WaveStatus::NotComputed`, et la vague suivante démarre avec tous les
  skills prêts, plus un avertissement.
- **Arrêt** : le run s'arrête à la première vague ratée.

`Run` liste des `WaveRun` (statut, `Vec<TurnLog>`, avertissements). Un `TurnLog` porte : le tick,
qui joue, le skill, la cible, une `Vec<HitLog>` (vide pour l'instant), et les PV de tous les
alliés et ennemis après le tour.

**Done when:** un test vérifie que, sans effet ni dégât, l'ordre des tours alliés est celui de
`turns::simulate` pour l'équipe GB12 du dépôt ; d'autres tests couvrent l'ordre différent, le cut
d'une vague `one_shot`, le report des cooldowns entre vagues et l'arrêt à la première vague ratée.

**Departures:** `simulate(plan: &CombatPlan, allies: &[Fighter], floor: &Floor, skills: &Skills) -> Run` (étage obligatoire ; `skills` sert aux ennemis). `Fighter { name, position, element, max_hp, hp, atk, def, speed, crit_rate, crit_dmg, skills: Vec<(Skill, u8)> }` (`Default`), `Fighter::from_enemy(&Enemy, position, &Skills)` (skills niveau 1, CR = `crit_bonus`, CD = `ENEMY_BASE_CD`), `Fighter::skill(slot)`. `resolve_enemy(foes: impl IntoIterator<Item = &str>, name, number) -> Result<Option<usize>, String>`. `Run { waves }` + `Run::failure()` ; `WaveRun { wave, status, turns, warnings }` ; `WaveStatus::{Cleared, Failed(Failure), NotComputed}` ; `TurnLog { tick, actor: Target, actor_name, slot, skill, target, hits: Vec<HitLog>, allies_hp, enemies_hp }` ; `HitLog` vide (tâche 5). `Failure::{OrderMismatch, Cut, Missing, NoSkill, OnCooldown, NoPriority, Invalid, Stalled}` avec `Display`. La cible d'une entrée de priorité l'emporte sur celle du tour ; sans liste, un tour sans skill joue S1. Objectif vide = mort. Garde-fou de 2 000 ticks par vague (`Stalled`). Points d'accroche privés : `Battle::ally_turn`, `Battle::enemy_turn`, `Unit::has_def_break()` (faux jusqu'à la tâche 6). Pas de `Serialize`. **Reportés à la tâche 5** (il faut des morts) : tests du report des cooldowns entre vagues et de la remise à zéro après une vague non calculée.

### Task 5: Dégâts et crit coup par coup

**Files:** `src/combat/damage.rs` (nouveau), `src/combat/engine.rs`, `tests/combat_engine.rs`

Chaque coup d'un skill de dégâts : la formule (avec les variables de combat de la tâche 1, sur les
PV au moment du coup), × (1 + bonus des montées au max), × le nombre de coups, × le crit, × la DEF
de la cible (`1000 / (1140 + 3,5 × DEF)`), × 0,972. Reprendre le calcul de
`derived::DerivedCriteria::values`, sans le dupliquer s'il se partage proprement.

- **AoE** (`Skill::aoe`) : tous les ennemis vivants, chacun avec son propre calcul.
- **Crit, par cible** : CR + 15 si avantage d'élément sur **cette** cible, − 15 si désavantage, Pure
  neutre (reprendre les règles d'élément de la fiche cap-accu-crit). À 100 ou plus, le coup
  critique ; sinon, pas de crit, et `HitLog` porte l'alerte avec le CR atteint. En désavantage, le
  coup est aussi écrasé (× 0,7).
- **PV** : ils descendent et un ennemi meurt à 0. Une vague `one_shot` réussit si l'objectif meurt
  avant le premier tour ennemi.

`HitLog` : cible, dégâts, crit (oui/non), CR atteint, écrasé, PV restants.

**Done when:** un test calcule à la main un coup de Teshar S1 sur un Golem de GB12 et retrouve
la valeur de `HitLog` ; d'autres tests couvrent le crit non capé contre une cible sans avantage,
une AoE à deux cibles d'éléments différents, et `Failure::Missing` avec le bon reste de PV.

**Departures:** `combat::damage::{Attack, Strike, def_factor, element_cr}` : `Attack::new(&Skill) -> Result<Option<Attack>, String>` (`None` : pas de formule), `Attack::strike(&self, attacker: &Fighter, target: &Fighter, target_def: f64) -> Strike { damage, crit, crit_rate, glancing }` ; `config::element_beats(attacker, defender)` (partagé avec `cap_crit`). `HitLog { target, target_name, damage, crit, crit_rate, glancing, hp_left, alert }`. `Fighter::crit_dmg` en points (%). Un `HitLog` par cible et par tour (crit tout ou rien sur les coups multiples). Un skill visant un allié ne frappe jamais, même en AoE. Cible unique déjà morte ou formule illisible : avertissement de vague. `LEVEL` vaut 0 (seuls des boucliers et soins en dépendent). `derived.rs` non modifié : le facteur de DEF est réécrit dans `damage.rs`. Les tests du report des cooldowns et de la remise à zéro (reportés de la tâche 4) sont faits. Point d'accroche pour la tâche 6 : `Unit::defense()`, et les effets s'appliquent juste après `Battle::strike` dans `ally_turn`.

### Task 6: Effets et passifs

**Files:** `src/combat/effects.rs` (nouveau), `src/combat/passives.rs` (nouveau), `src/combat/engine.rs`, `tests/combat_engine.rs`

Lire les `SkillEffect` du skill joué et appliquer, à 100 %, les effets de la fiche :
- **Debuffs et buffs** : `Decrease DEF`, `Increase ATK`, marque, ignore DEF. Prendre les noms
  exacts dans `/api/v2/skill-effects/`. Leur durée est `quantity` tours, et elle baisse à la fin de
  chaque tour du porteur.
- **Barre d'attaque** : `Increase ATB`, de `quantity` %, ou 100 % avec `all` (les retraits, `Decrease ATB`, sont ignorés : décision du 2026-12-10).
  Elle s'applique au tick suivant, comme un full boost de `turns.rs`.
- **Cible** : `self_effect`, l'allié visé ou tous (`aoe`), selon les champs.
- **Ignorés sans bruit** : soins, boucliers, contrôles (stun, gel, sommeil), purge, résurrection.
- **Tout autre effet** : un avertissement sur le `TurnLog` (« unhandled effect: X »).

Une condition `note` connue (« If at full HP ») se vérifie ; une note inconnue donne un
avertissement et l'effet n'est pas appliqué. `TurnLog` porte les effets posés et ceux qui sont
actifs.

**Table des passifs**, indexée par nom de skill, à la main :
- **Teshar `Tempest (Passive)`** : après une attaque à son tour, si le passif est prêt, une frappe
  AoE en plus avec la formule du passif, puis son cooldown. Le cooldown est remis à zéro si un
  ennemi meurt de ses coups ce tour-là.

La condition de priorité `def_break` lit l'effet DEF↓ de la cible.

**Done when:** un test GB12 vague 2 (Prilea S3 → Kuhn, Teshar → Kuhn, Teon S2 → Teshar, Teshar S1
→ Kuhn) montre DEF↓ sur Kuhn, *Tempest* après le premier coup de Teshar, et Teshar qui rejoue
tout de suite après Teon avec ATK↑ et des dégâts × 1,5 sur la part ATK ; un test sur Luna S3
vérifie le boost « si PV pleins » ; un effet inconnu donne bien l'avertissement.

**Departures:** `EffectKind::{DefBreak, AtkUp, Brand}` (`label()`, `harmful()`), `ActiveEffect { holder: Target, kind, turns }` (l'unité des pastilles), `AtbChange { holder, percent: u32 }`, `PassiveLog { skill, hits }`, `is_passive(&Skill)` (drapeau SWARFARM **ou** nom `Tempest (Passive)` : l'entrée 3218 a le drapeau faux), `passives::TEMPEST`. `TurnLog` gagne `passive`, `applied` (durée réellement gardée), `atb`, `active` (alliés puis ennemis) et `warnings`. `Battle::strike` prend `ignore_def`. Chances ignorées (tout passe, y compris un Ignore DEF à 25 %). Ignore DEF = effet porté par le skill, pour sa propre frappe. Un effet posé sur soi à son tour saute la première décrémentation ; une réapplication garde la plus longue durée, sans cumul ; une vague non calculée efface les effets. Un effet visant le mauvais camp donne « no valid holder » ; `Mark` n'est pas géré (avertissement), seul `Brand` vaut +25 %. **Retraits de barre (`Decrease ATB`) ignorés** sur décision de l'utilisateur. *Tempest* : le vrai skill de Teshar (3213) n'a pas de formule, repli sur 3,7 × ATK (`TEMPEST_MULTIPLIER`, celle de 3218) ; il se déclenche après un skill actif qui a touché, et revient prêt si un ennemi meurt de l'un de ses coups du tour (skill actif ou *Tempest*).

### Task 7: Ennemis qui jouent et tapent

**Files:** `src/combat/engine.rs`, `src/combat/damage.rs`, `tests/combat_engine.rs`

Dans une vague `one_shot = false`, un ennemi joue à son tour le skill de plus haut slot, actif
et prêt, parmi ses `Enemy::skills` (il lit le cache `Skills`, de la même façon que les alliés).
- **Cible** : un skill à cible unique vise l'encaisseur du plan, ou le premier allié vivant s'il est
  mort ; une AoE vise tous les alliés.
- **Dégâts** : toujours critiques (CD 50 + `crit_bonus`), × 1,028, réduits par la DEF de l'allié
  touché ; ses effets suivent la tâche 6.
- **Échec** : un allié meurt, ce qui donne `Failure::AllyDied`.
- **Boss et passifs inconnus** : un ennemi sans skill dans le cache n'attaque pas et laisse un
  avertissement. Les passifs de boss ne sont pas gérés : un avertissement par vague.

**Done when:** un test sur la vague du boss de GB12 avec `one_shot = false` fait taper le boss sur
l'encaisseur avec des dégâts calculés à la main ; un autre test donne `AllyDied` avec un encaisseur
fragile.

**Departures:** `Failure::AllyDied { ally }` (« Luna died ») ; `Attack::at_level(skill, level)` (`Attack::new` = niveau max) ; `Attack::strike_enemy(attacker, target, target_def) -> Strike` : toujours critique, jamais écrasé (pire cas pour nous), × 1,028. `Fighter::from_enemy` : CR 100, CD = 50 + `crit_bonus` (la tâche 4 mettait `crit_bonus` dans le CR). Skills ennemis au **niveau 1** (SWARFARM ne donne pas leur niveau), bonus et cooldown compris. Effets ennemis par la même mécanique (`actor: Target` : buff du côté du lanceur, debuff en face). Avertissements une fois par vague : « enemy passives are not modeled » (vagues où les ennemis attaquent et ont un passif), « has no skill in the cache ». Contrôles ignorés sans bruit élargis : `Provoke`, `Silence`, `Oblivion`, `Unrecoverable`. Le repli « encaisseur mort → premier allié vivant » existe mais n'est pas atteignable (le run s'arrête à la première mort). Tests : Kuhn (vague 2) et Ancient Giant (vague 4 : S2 22 885 puis S1 15 227 sur l'encaisseur à 1 000 DEF).

### Task 8: Combattants depuis l'export ou le build, et commande CLI

**Files:** `src/combat/fighters.rs` (nouveau), `src/main.rs`, `src/report.rs` si besoin, `tests/combat_fighters.rs` (nouveau)

`combat::fighters(config, team, report: Option<&Report>, use_build: bool, skills) -> Vec<Fighter>`
donne les stats de combat de chaque membre : la fiche (runes actuelles de l'export, ou celles du
build du `Report`) plus les pourcentages de combat déjà calculés pour `DMG` (tours, guilde, lead,
sets Fight : `DerivedCriteria::combat_pct` et `cd_points`), la vitesse de combat, le CR plus le lead
CR de l'équipe (`config::lead_pct`), et ses skills lus dans l'export (`Monster::skills`), comptés
au niveau max.

`swrayon combat <toml> [--team <nom>] [--build]` affiche le run en texte : une ligne par tour
(qui, skill, cible, dégâts par coup, crit ou alerte, effets), les PV après chaque tour, le
verdict de chaque vague, l'échec. L'ajouter aux raccourcis de `.cargo/config.toml` si le format s'y
prête.

**Done when:** un test sur la fixture d'export retrouve les PV, l'ATK et la vitesse de combat
que donne `DerivedCriteria` pour le même monstre ; `cargo run -- combat data/criteria-gb12teshar.toml`
tourne sur le compte local.

**Departures:** `combat::fighters(config: &Config, entry: &TeamEntry, account: &Account, bestiary: &Bestiary, skills: &Skills, report: Option<&Report>) -> Result<Vec<Fighter>, String>` (`report: Some` = le build ; un membre absent du rapport ou avec un `problem` est une erreur) ; `Fighter.name` = le nom écrit dans `entry.members` (passer `&entry.members` à `combat::plan`). Skills au **niveau réel** de l'export : cooldown au niveau réel, dégâts au niveau max comme `DMG`. `atk_buff` du TOML non compté (l'ATK↑ est un effet). Lead CR recalculé avec `lead_pct` (un lead de raid d'une autre équipe n'est pas vu). `combat::render(run, allies, floor) -> String` et `combat::enemy_labels(names) -> Vec<String>` (doublons numérotés `Golem 1`, `Golem 2`), à réutiliser dans la GUI. `swrayon combat <toml> [--team <nom>] [--build] [--export <file>]`, alias `cargo combat` ; `--build` relance l'optimiseur et réécrit `result.json` (le `Report` ne se relit pas). Hors tâche, corrigé ici : **notes SWARFARM en liste blanche, pire cas** (décision utilisateur) : s'appliquent les positions de coup, « Guaranteed… », « After attacking », « 100% chance if… » ; s'évaluent « If at full HP » et « Elemental Advantage » (contre la cible choisie, `plan_effects` prend la cible) ; tout le reste avertit et n'est pas appliqué. `Remove Buff` ignoré sans bruit. Debuffs d'un skill posés à la fin du skill (`ponytail`, dette technique).

### Task 9: Onglet « Combat » de la GUI

**Files:** `gui/src/main.rs`, `gui/src/combat/mod.rs` (nouveau), `gui/src/combat/timeline.rs` (nouveau)

Ajouter `Tab::Combat` après Result. En haut : le choix de l'équipe, la bascule « Current runes /
Optimized build » (grisée sans `Report`) et le verdict global. Sans export, sans skills ou avec
un cache sans effets (`Skills::has_effects()`), un message dit quoi faire (« Run Update bestiary »).
Les erreurs de `combat::plan` s'affichent telles quelles.

**Une frise par vague** :
- **En-tête** : le numéro de la vague, les ennemis avec leurs icônes (module `icons`), le
  statut (vert, rouge, gris pour « not computed »).
- **Une carte par tour** : l'icône de l'acteur, le skill, la cible ; les coups (dégâts, crit,
  alerte en orange) ; les effets en pastilles ; les barres de PV des alliés et des ennemis après le tour.
- **Pliage** : les vagues réussies sont pliées et se déplient ; la vague ratée est dépliée, avec
  l'échec en rouge sous son dernier tour.

Le run se recalcule quand l'équipe, la bascule, les critères ou le `Report` changent, pas à chaque
frame. Suivre le style des cartes de l'onglet Result (`gui/src/result/cards.rs`).

**Done when:** `cargo gui` montre l'équipe GB12 avec une séquence de vague 2 ; une séquence trop
faible montre la vague rouge dépliée avec ses barres de PV ; `cargo build -p swrayon-gui` passe
sans warning.

**Departures:** `gui::combat::{ui, CombatTab, Sim}` (`Sim { team, allies, floor, run, ally_icons, enemy_icons }`, icônes résolues une fois au calcul) et `timeline::wave(ui, &App, &Sim, &WaveRun)`. Recalcul sur changement de clé (critères, équipe, bascule, rapport) et `CombatTab::invalidate()` appelé au chargement d'un export et après « Update the bestiary ». L'état plié d'une vague dépend de l'équipe et de l'échec : une vague qui devient rouge s'ouvre. Icône ennemie cherchée par nom dans le bestiaire, 3 lettres à défaut. **Pas vu à l'écran** : aucun affichage ni capture sur la machine de dev, la mise en page reste à vérifier à l'œil.

### Task 10: Exemple GB12 et documentation

**Files:** `data/criteria-gb12teshar.toml`, `criteria.example.toml`, `docs/simulateur-combat.md`, `README.md`, `docs/dette-technique.md`

Ajouter à l'équipe GB12 l'encaisseur, les listes de priorités et des séquences pour les vagues 2 et
4, et un exemple commenté dans `criteria.example.toml`. Passer le statut de la fiche à « livré »,
avec ce qui n'est pas géré : passifs de boss, soins, boucliers, contrôles, artefacts, reliques. Ajouter la
commande `combat` au README. Noter dans la dette technique les écarts restés ouverts (variance
non vérifiée en jeu, passifs ajoutés à la main).

**Done when:** `cargo run -- combat data/criteria-gb12teshar.toml` donne un run lisible de bout
en bout ; les liens des docs marchent.

**Departures:** encaisseur GB12 = `Homunculus(Attack)` (meilleurs PV et DEF de combat). Séquences sans skill, dans l'ordre réel du moteur : les listes de priorités choisissent. Run sur le compte local : vague 2 nettoyée en one-shot (Kuhn à 102 PV avant le S3 de Luna), vague 4 nettoyée au tick 12 avant tout tour ennemi (les coups ennemis ne sont donc pas exercés par cet exemple), vagues 1 et 3 non calculées.

---

## Ajout du 2026-12-10 : éditer depuis la GUI

Décisions : on édite dans l'onglet Combat, et la simulation se relance à chaque modification ;
on sauvegarde avec le bouton Save habituel, dans le TOML. Les tours de séquence se saisissent avec
des listes déroulantes, plus un bouton « Fill in game order ». Les listes de priorités ont le même
éditeur en lignes.

### Task 11: Suggestion d'ordre et écriture des entrées

**Files:** `src/combat/plan.rs`, `src/combat/engine.rs`, `src/combat/mod.rs`, `tests/combat_plan.rs`, `tests/combat_engine.rs`

`combat::suggest_sequence(plan, allies, floor, skills, wave) -> Vec<PlannedTurn>` rejoue la vague
**sans séquence**. À chaque tour allié, le monstre joue le choix de sa liste de priorités (S1
s'il n'en a pas) contre le premier ennemi vivant de l'objectif, et les effets et boosts
s'appliquent comme d'habitude (le boost de Teon donne bien un tour en plus à Teshar).

- **Arrêt** : au premier tour ennemi d'une vague `one_shot`, à la mort de l'objectif, ou après
  12 tours alliés.
- **Ce qui est renvoyé** : les tours alliés dans l'ordre réel, avec le skill **non fixé**
  (`slot: None`) et la cible jouée.
- **Réutilisation** : le moteur de la tâche 4, sans dupliquer sa boucle (par exemple une option
  interne « mode suggestion »).

Écriture inverse du parseur de la tâche 3 :
- `combat::format_turn(turn, members, wave_enemies) -> String` donne `Prilea S3 -> Kuhn` ou
  `Teshar -> Golem 2` (numérotation de `enemy_labels`).
- `combat::format_priority(priority, members) -> String` donne `S3 -> Teshar if !def_break`.

**Done when:** un test fait l'aller-retour `plan` → `format` → `plan`, identique pour l'exemple
GB12 de la fiche (tours et priorités) ; un test sur `suggest_sequence` pour GB12 vague 2 donne
Prilea, Teshar, Teon, Teshar dans cet ordre (le boost de Teon compris), avec les vitesses du
test d'ordre de la tâche 4.

**Departures:** `suggest_sequence(plan, allies, floor, skills, wave: usize /* à partir de 1 */) -> Vec<PlannedTurn>` (vide si la vague n'existe pas ou si une vague précédente échoue) ; `format_turn(turn, members: &[String], wave_enemies: &[Enemy]) -> String` ; `format_priority(priority, members) -> String`. `simulate` et `suggest_sequence` partagent `run_waves` ; les vagues d'avant sont rejouées avec leur séquence (PV et cooldowns reportés) ; la séquence déjà écrite de la vague visée est ignorée. Un échec de `ally_turn` arrête la suggestion avec les tours déjà trouvés.

### Task 12: Éditeur dans l'onglet Combat

**Files:** `gui/src/combat/mod.rs`, `gui/src/combat/editor.rs` (nouveau), `gui/src/combat/timeline.rs`

Tout s'écrit dans `app.criteria.teams[équipe]` (`tank`, `script`, `wave`) avec les formateurs de la
tâche 11. La clé de cache contient déjà les critères, donc le run se recalcule seul. Le bouton Save
existant écrit le TOML.

**En haut, une section repliable « Team setup »** :
- **Encaisseur** : une liste déroulante des membres, plus « none ».
- **Une liste de priorités par membre**, en lignes réordonnables (↑ ↓ ✕, + entrée) :
  - *skill* : les skills actifs du monstre avec leur nom (`S3 Boar Hunt`), sans les passifs ;
  - *cible* : aucune, un membre, ou un ennemi par son nom ;
  - *condition* : none, `def_break` ou `!def_break`.

**Dans chaque vague, au-dessus de sa frise, un éditeur de séquence** :
- **Vague sans séquence** : un bouton « Add a sequence ».
- **Vague avec séquence** : la case `one_shot`, « Fill in game order » (remplace les tours par
  `suggest_sequence`, après confirmation si la séquence n'est pas vide), « + turn », « Remove the
  sequence ».
- **Une ligne par tour**, avec ↑ ↓ ✕ :
  - *monstre* : les membres ;
  - *skill* : Auto, ou les skills actifs avec leur nom ;
  - *cible* : les membres et les ennemis de la vague, numérotés.

**Entrée illisible** : une entrée du TOML que le parseur refuse reste affichée en texte brut,
en rouge, avec l'erreur et un ✕. L'éditeur ne l'efface jamais en silence.

L'erreur de `combat::plan` reste affichée, et l'éditeur reste utilisable même quand le plan est
refusé, pour pouvoir corriger.

**Done when:** `cargo build -p swrayon-gui` passe sans warning ; à la main, depuis l'onglet Combat :
choisir l'encaisseur, ajouter une séquence à la vague 1, la remplir dans l'ordre du jeu, changer
une cible, et voir la frise changer ; Save écrit un TOML que `cargo combat` relit à l'identique.

**Departures:** `combat::parse_turn_entry(text, members, wave_enemies) -> Result<PlannedTurn, String>` et `combat::parse_priority_entry(text, members, floor: Option<&Floor>) -> Result<Priority, String>` (même grammaire que `plan`, qui s'en sert). GUI : `gui/src/combat/editor.rs` (`Setup`, reconstruit seulement quand l'équipe hors tank/script/vagues, les autres équipes, les `[[monster]]` ou la génération changent ; `team_setup`, `sequence`, `stray_waves`, `EditorState`). « Team setup » replié par défaut ; le bloc de séquence n'est pas repliable. Seule la ligne modifiée est réécrite. Les entrées `[[team.wave]]` que l'éditeur ne peut pas montrer (vague 0 ou hors de l'étage, pas de donjon, vague déclarée deux fois) sont listées en rouge avec un ✕, comme les `script` d'un nom hors de l'équipe. L'aller-retour d'écriture est testé par `config::write`/`read` (`edited_entries_survive_write_and_read`). **Pas vu à l'écran.**
