# Artefacts, reliques et presets

**Goal:** optimiser les 2 artefacts et la relique de chaque monstre avec ses runes, compter leurs
effets dans la fiche, `DMG` et le simulateur, faire porter `DMG` sur les cibles des séquences et
exiger que l'équipe nettoie l'étage, avec des runes partagées entre équipes (presets), selon
`docs/artefacts-reliques.md`.

## Global Constraints

- Les règles viennent de `docs/artefacts-reliques.md` (tableaux « Décidé »), des ADR 0001 et 0002
  et du résumé ci-dessous ; en cas de doute, la fiche fait foi ; une règle qui n'y est pas se
  demande.
- Décisions de l'interview du 2026-12-12, qui complètent la fiche :
  - intangibles (`unit_style` 98, et l'intangible d'élément) **ignorés** : lus, jamais proposés ;
  - formule swcalc partout : défense `1000 / (1142 + 3,572 × DEF)`, montées de skill additives
    dans le crit (`1 + CD + montées`), DMG% en un seul terme additif (élément + Conquest),
    dégâts en plus par coup, hors crit, DEF, DMG% et variance ;
  - crit : dans une équipe de donjon, un coup est critique seulement si CR de fiche + lead +
    avantage d'élément contre cette cible ≥ 100, ou avec `assume_crit` ; sinon il ne l'est pas.
    Hors donjon : la moyenne `1 + CR × CD` d'aujourd'hui ;
  - CD cible unique (224) jamais sur un skill `aoe` ; CD 222 = valeur × PV % de la cible, 223 =
    valeur × (1 − PV %), linéaires ; CD de première attaque (411) sur le premier coup de chaque
    skill, simulateur seulement ;
  - `DMG` d'un monstre qui a des tours dans les `[[team.wave]]` de son équipe = somme de ses
    tours, chacun contre sa vraie cible (un skill `aoe` contre tous les ennemis de la vague),
    cibles à PV pleins ; sans tour dans une séquence, `skill` comme aujourd'hui ;
  - formules sur les PV restants acceptées : optimiseur à PV pleins (lanceur à `low_hp` avec
    `hp = "low"`), simulateur sur les PV réels, relus **avant chaque coup** ;
  - contrainte de kill : une équipe dont tous les membres ont un build est simulée au pire
    scénario ; elle échoue si l'étage n'est pas nettoyé à la fin de la séquence ou si un allié
    meurt (vague `one_shot = false`) ;
  - relique : main en % de la base, dans la fiche ; propriété `floor(stat / X) × b` sur la stat
    de combat sans buffs (fiche + tours + guilde + lead) ; Conquest dans le DMG% ; Resolute dans
    les réductions des coups ennemis, hors `EHP`.
- **Chaque raccourci** porte un `// ponytail:` qui nomme sa limite **et** une ligne dans
  `docs/dette-technique.md` (règle de `CLAUDE.md`), dans le commit de la tâche.
- Code et messages en anglais ; commentaires en français, comme le reste du dépôt. Aucune
  nouvelle dépendance. Tests d'intégration dans `tests/`, fixtures faites main dans
  `tests/fixtures/` ; un test sur le vrai export est `#[ignore]` et ne copie rien de `data/`.
- Un vieux cache (`data/bestiary.json`, `data/skills.json`) et un vieux TOML se lisent toujours
  (`serde(default)`) ; un TOML sans `[[team.wave]]` ni artefact donne le même rapport qu'avant,
  aux nouvelles valeurs de la formule swcalc près.
- `cargo tr` et `cargo clippy --workspace --all-targets -- -D warnings` passent à chaque tâche.
- Temps : `cargo opt data/criteria-gb12teshar-nb12astar.toml` prend **27,5 à 28,5 s** avant la
  tâche 1 (mesuré le 2026-12-12 sur `origin/main` 238f079, 24 threads, binaire release) ; mesuré
  à nouveau après les tâches 6 et 10. Au-delà de 2× : une ligne de dette, pas de coupe dans
  l'exactitude.
- Noms partagés entre tâches :
  - module `swrayon::gear` (tâche 1, codé) : `Artifact { id, slot, element, archetype,
    intangible, rank, level, main: Option<(export::Stat, f64)>, effects: Vec<(u16, f64)>, owner:
    Option<u64> }`, `Relic { id, family, stat: RelicStat, upgrade, main: Option<(export::Stat,
    f64)>, threshold, bonus, engraved: Vec<u64> }`, `RelicFamily { Conquest, Resolute, Valiant,
    Timeless, Primal, Restore }`, `RelicStat { Hp, Atk, Def, Spd }`, `gear::relic_kind(type)`,
    `gear::removal_cost(rank) -> Option<u32>`, `gear::effect_name(id)`, `gear::max_roll(id)`,
    `gear::element_effect(element, received)` ; `Account::{artifacts, relics, warnings}` ;
  - à venir dans `gear` : `Loadout<'a> { artifacts: [Option<&'a Artifact>; 2], relic: Option<&'a
    Relic> }`, `DmgMods`, `gear::effect_id(name)` ;
  - `Bestiary::archetype(master_id) -> Option<u8>` (1 attaque, 2 défense, 3 PV, 4 support) ;
  - module `swrayon::damage` : `HitInput`, `Crit { Never, Always, Expected(f64) }`, `hit`,
    `def_factor` ;
  - `stats::sheet_with_gear(m, runes, &Loadout) -> Stats` ;
  - `derived::{DamageUse, Foe}`, `DerivedCriteria::{uses, crit_capped, lead_cr, low_hp}` ;
  - `search::Build { runes: [RuneId; 6], artifacts: [Option<u64>; 2], relic: Option<u64> }`,
    `SearchOutcome::Found { build: Build, score }` ;
  - `config::HpState { Full, Low }`, `MonsterEntry::{hp, proposals, artifact_weights}`,
    `TeamEntry::{preset, low_hp}`, `Team::{preset, low_hp}`, `ResolvedMonster::team:
    Option<usize>` ;
  - `Assignment::{team, artifacts, relic}`, `MonsterReport::{team, artifacts, relic,
    proposals}`, `report::Origin::Preset` ;
  - `combat::Fighter::gear`, `PlannedTurn::hp: Option<HpState>`, `combat::fighters` qui prend les
    builds.

---

### Task 1: Artefacts et reliques de l'export

**Files:** `src/gear.rs` (nouveau), `src/export.rs`, `src/lib.rs`, `tests/fixtures/mini_export.json`, `tests/export.rs`, `tests/gear.rs` (nouveau)

Lire `unit_list[].artifacts`, `artifacts`, `unit_list[].relics` et `relics` (format dans la fiche,
section « Ce que contient l'export »). Un `Artifact` garde `slot` (`type` : 1 élément, 2
archétype), `element` (`attribute`, mêmes ids que l'élément d'un monstre), `archetype`
(`unit_style`), `intangible` (`unit_style` 98 ; l'intangible d'élément n'a pas de code connu : un
`attribute` hors 1–5 sur un artefact d'élément compte comme intangible, avec un `// ponytail:`),
`main` (100 PV, 101 ATK, 102 DEF en valeur fixe → `Sheet`), `effects` (`[id, valeur]` de chaque
sub, valeur déjà montée) et `owner` (`occupied_id`, 0 = libre). Une `Relic` garde sa famille et sa
stat lue d'après la table `type` → relique de la fiche (type inconnu : relique ignorée et
avertissement), `upgrade_curr`, `main` (`pri_effect` 100/101/102 = PV/ATK/DEF en %), `threshold`
et `bonus` (`sec_effect`), et `engraved` (les `unit_id` qui la portent dans `unit_list[].relics`,
même `rid`). Un export sans ces clés se lit (vides).

`gear.rs` porte aussi les tables : nom court anglais de chaque effet d'après SWEX `mapping.js`
(« Life Drain », « S3 Recovery », « CD S3 »…, pour `artifact_weights`), roll max SWARFARM de la
fiche (1 roll = cette valeur), coût de retrait par rang (300, 2 000, 5 000, 15 000, 30 000).
Attention : les effets 300–304 et 305–309 suivent l'ordre Feu, Eau, Vent, Lumière, Ténèbres,
différent des ids d'élément de l'export (1 Eau, 2 Feu, 3 Vent, 4 Lumière, 5 Ténèbres).

La fixture gagne 3 artefacts (un d'élément équipé, un d'archétype libre, un intangible) et
2 reliques (une gravée), valeurs inventées.

**Done when:** les tests lisent la fixture (champs, propriétaire, intangible, relique gravée) et
un export sans artefacts ; un test `#[ignore]` sur le vrai export compte 830 artefacts dont 6
intangibles et 10 reliques ; les tables répondent pour 219, 222, 300, 402 et 410.

**Departures:**
- Noms codés :
  - `gear::max_roll` ;
  - `Relic::{stat: RelicStat, upgrade}` ;
  - `main: Option<(export::Stat, f64)>` (`Hp`/`Atk`/`Def` pour un artefact, `HpPct`/`AtkPct`/`DefPct` pour une relique) ;
  - `removal_cost -> Option<u32>` ;
  - en plus : `relic_kind`, `element_effect` (id d'élément de l'export → 300–304 ou 305–309).
- `Account` dérive `Default` et gagne `warnings` (« relic N ignored: unknown type X »), que `compute` affiche avant ceux de la config.
- `max_roll` rend `None` pour 203, 207, 211–213, 216, 217, 225 et 404–409. Il donne 14 pour 200–202 et les plages d'Ellia pour 204–206.
- Fixture : 4 artefacts (dont un effet inconnu 999, un intangible d'élément `attribute` 6, un `unit_style` 98) et 3 reliques (dont une de type inconnu).
- Tests dans `tests/gear.rs`.

### Task 2: Archétype SWARFARM dans le bestiaire

**Files:** `src/bestiary.rs`, `tests/fixtures/mini_bestiary.json`, `tests/` (test du bestiaire existant ou nouveau)

`Entry` gagne `archetype` (champ `archetype` de `/api/v2/monsters/` : `attack`, `defense`, `hp`,
`support`, `material`, `none`), en `serde(default)`. `Bestiary::archetype(master_id)` rend 1 à 4
comme `unit_style`, `None` pour `material`, `none` ou un vieux cache. Rafraîchir
`data/bestiary.json` avec `cargo bestiary` (hors dépôt : seul le code change).

**Done when:** un test lit une entrée avec et sans `archetype` ; `Bestiary::archetype` rend la
bonne valeur pour les 4 archétypes et `None` sinon.

**Departures:**
- `Entry::archetype` est une `String`.
- L'API écrit `Attack`, `Defense`, `HP`, `Support` et `Material` (relevé le 2026-12-12) : la comparaison ignore la casse.
- `data/bestiary.json` reste à rafraîchir avec `cargo bestiary` ; d'ici là, `archetype` rend `None` et aucun artefact d'archétype n'est proposé.

### Task 3: Une seule formule des dégâts (swcalc)

**Files:** `src/damage.rs` (nouveau), `src/derived.rs`, `src/combat/damage.rs`, `src/config.rs`, `src/lib.rs`, `tests/derived.rs`, `tests/combat_engine.rs`, `tests/damage.rs` (nouveau)

`damage::hit(&HitInput) -> f64` : `(base × (1 + crit) × (1 + DMG%) × défense × variance +
dégâts en plus) × (1 − réductions) × (1 + amplis)`, avec `crit` = montées + CD + CD d'artefact si
le coup crit (`Crit::Always`), 0 sinon (`Never`), la moyenne `cr × (montées + CD …)` plus les
montées hors crit pour `Expected(cr)` (montées toujours comptées, comme dans la fiche : `1 +
montées` sans crit). `def_factor` passe à `1142 + 3,572`. `derived.rs` et `combat/damage.rs`
appellent `hit` ; plus aucune constante de dégâts ailleurs. `EHP` prend aussi `def_factor`, pour
rester l'inverse d'un coup.

Règle de crit en donjon : `DerivedCriteria` gagne `crit_capped: bool` (vrai pour un membre d'une
équipe avec donjon) et `lead_cr`. Avec `crit_capped`, un coup est `Always` si `assume_crit` ou si
CR de fiche + `lead_cr` + avantage d'élément contre la cible ≥ 100, `Never` sinon ; sans,
`Expected` comme aujourd'hui. `config::apply_team_context` les pose (le lead CR est déjà calculé
pour `cap_crit`). Le majorant tangent de `search` ne s'applique plus au cas `crit_capped` sans
`assume_crit` (marche en CR) : borne du coin seule, comme la moyenne aujourd'hui.

Les valeurs attendues des tests existants changent (environ −15 % sur `DMG` d'un nuker à 200 %
de CD) : les recalculer à la main dans le test, avec la formule en commentaire.

**Done when:** `tests/damage.rs` vérifie un coup critique, un non critique, un coup avec dégâts
en plus (non multipliés par le crit ni la DEF) et l'élément dans le DMG% ; `DMG` d'un membre de
donjon sous le cap vaut le coup non critique ; `cargo tr` passe.

**Departures:**
- Noms :
  - `damage::{def_factor, Crit, HitInput, hit, element_cr}`, `HitInput { formula, skillups, hits, crit, crit_dmg, dmg_pct, target_def, variance, additional }` ;
  - `DerivedCriteria::{crit_capped, lead_cr, target_element}` (`target_element` = élément du boss ; `None` avec une `target` d'équipe : neutre). La tâche 5 le remplace par les cibles des tours.
- `dmg_pct` et `additional` restent à 0 dans `derived` et `combat`, marqués `// ponytail:`. Les tâches 4 et 5 les remplissent.
- `combat::damage` réexporte `def_factor` et `element_cr`.
- Valeurs recalculées :
  - Kuhn 8 510 → 8 377 ;
  - EHP du test 28 900 → 29 280 ;
  - Luna S3 contre le boss de GB12 : 18 104,86.
- `docs/ehp-degats.md` cite encore `1140 + 3,5` : à reprendre à la tâche 12.

### Task 4: Les effets d'un équipement sur un monstre

**Files:** `src/gear.rs`, `src/stats.rs`, `src/derived.rs`, `src/assign.rs` (`equipped_build`), `src/combat/fighters.rs`, `tests/gear.rs`, `tests/stats.rs`

`stats::sheet_with_gear(m, runes, &Loadout)` = `sheet_with_intangible` + main des artefacts
(valeur fixe) + main de la relique (% de la base). `gear::relic_bonus(relic, combat)` rend la
propriété unique sur les stats de combat sans buffs : `floor(stat lue / X) × b`, en ATK/DEF/PV %
de la base (Valiant, Timeless, Primal), en DMG% (Conquest) ou en réduction (Resolute) ; Restore
ignorée (`// ponytail:`). `gear::DmgMods::of(loadout, monstre)` additionne les effets d'artefacts
qui touchent les dégâts : CD par slot (400–403, 410 sur S3 et S4), 411, 224, 222, 223, dégâts en
plus (218–221, en % par stat), dégâts infligés par élément (300–304), et côté défense 214 et
305–309 pour le simulateur. Un artefact intangible n'entre jamais dans un `Loadout`.

`derived::values` reçoit les `DmgMods` et le bonus de relique (fiche des PV, ATK, DEF de combat
bonus compris ; DMG% Conquest). `equipped_build` et `combat::fighters` (sans rapport) prennent
les artefacts et la relique en place du monstre : `swrayon current` montre la fiche équipée.

**Done when:** un test de fixture vérifie la fiche avec deux artefacts et une relique, le
`floor` du bonus de relique et les `DmgMods` ; un test `#[ignore]` sur le vrai export donne
**3 854 d'ATK de fiche à Teshar** ; `cargo current data/criteria-gb12teshar-nb12astar.toml`
tourne.

**Departures:**
- Équipement **en place** jusqu'à la tâche 6 :
  - `gear::equipped(account, unit_id)` le donne ;
  - il est porté par `DerivedCriteria::gear: GearEffects { points, mods, relic }`, posé à la fin de `config::resolve` ;
  - **convention** : toute fiche passée à `objective` ou `values` contient déjà l'équipement (`gear.apply`, `search::with_gear`, `bare_sheet` dans `search`).
- Noms :
  - `Loadout`, `DmgMods { skill_cd[4], first_hit_cd, single_cd, high_hp_cd, low_hp_cd, additional[4], element_dmg[5], cd_received, element_received[5] }` avec `of`, `dmg_vs`, `additional_per_hit` ;
  - `RelicProperty`, `RelicBonus`, `gear::relic_bonus` ;
  - `stats::{gear_points, sheet_with_gear}` ;
  - `derived::{CombatStats, DerivedCriteria::combat_stats}` ;
  - `DamageSkill::{slot, aoe}`.
- Teshar : 3 853,76, arrondi à 3 854 comme le jeu (le test arrondit).
- Dans la recherche :
  - la propriété unique de la relique est retirée du terme dérivé (`// ponytail:`), la main compte ;
  - le majorant tangent est coupé quand il y a des dégâts en plus (borne du coin) ;
  - `deps` ajoute les stats lues par les dégâts en plus.
- Le simulateur ne joue pas encore les effets (tâche 9), mais ses fiches comptent les mains et le bonus de relique.
- 5 lignes de dette ; la ligne « Artefacts ignorés » est retirée.
- `tests/search.rs` `real_export_benchmark` (`#[ignore]`, hors de cette tâche) prend le premier `.json` de `data/`, qui peut être `result.json`.

### Task 5: `DMG` sur les cibles des séquences

**Files:** `src/derived.rs`, `src/config.rs`, `src/skills.rs`, `src/search.rs` (`DerivedTerm::deps` seulement), `tests/config.rs`, `tests/derived.rs`

`DerivedCriteria::skill` devient `uses: Vec<DamageUse>` ; un `DamageUse` = un skill
(`DamageSkill`), son nombre de lancers, son flag `aoe` et ses cibles (`Foe { hp, def, element,
spd }`). `DMG` = Σ sur les uses, Σ sur les cibles, d'un `damage::hit` avec les `DmgMods` du
build : CD du slot, 224 si pas `aoe`, 222/223 à PV pleins, dégâts en plus × coups, élément de la
cible, crit selon la tâche 3.

`config::resolve` construit les uses d'un membre d'équipe à partir des `[[team.wave]]` de son
donjon : chaque tour où il joue, avec son slot écrit, ou à défaut la première entrée de sa liste
de priorités qui a une formule de dégâts (`// ponytail:` : ni cooldown ni condition à
l'optimisation) ; la cible du tour, ou tous les ennemis de la vague pour un skill `aoe` (PV, DEF,
élément et SPD de `Floor`). Réutiliser `combat::plan` pour lire les tours plutôt que de
reparser. Sans tour, `skill` (ou le slot par défaut) contre la cible d'aujourd'hui, comme avant.
Un `skill` écrit et des tours ensemble : les tours l'emportent, avec un avertissement.

`DamageSkill::new` et `default_damage_slot` acceptent les formules sur les PV restants : PV %
de la cible = 1, PV % du lanceur = 1, ou `low_hp` / 100 si le `[[monster]]` a `hp = "low"`
(`MonsterEntry::hp: Option<HpState>`, `HpState { Full, Low }` en `snake_case`). `low_hp` vient de
l'équipe (`TeamEntry::low_hp`, 30 par défaut). `dmg_weights` linéarise ce nouveau `DMG` comme
avant, sur la fiche équipée **et** l'équipement en place.

**Done when:** `criteria-gb12teshar.toml` (Teshar `skill = 2` et les 4 vagues) se résout sans
erreur ; un test de config vérifie les uses de Teshar (cibles de chaque vague, AoE comprise) ;
un test de `DMG` avec deux cibles d'éléments différents compte l'élément et le cap par cible ;
`hp = "low"` change la valeur d'une formule sur `ATTACK_CUR_HP_RATE`.

**Departures:**
- Noms :
  - `derived::{Foe { hp, def, element, spd }, Foe::unknown, DamageUse { skill, casts, foes }}` ;
  - `DerivedCriteria::{uses, low_hp, uses_label}` ; `skill` et `target_*` sont retirés ;
  - `config::{HpState, MonsterEntry::hp, TeamEntry::{low_hp, has_turns}}`. `Team::low_hp` n'existe pas encore : la tâche 9 le pose.
- Un membre qui a des tours mais aucun qui frappe (boosts, soins) garde `skill` contre le boss.
- `needs_skills` et `needs_dungeons` sont vrais dès qu'une équipe a des tours, en avance sur la tâche 10.
- Une erreur de `combat::plan` dans une équipe à tours fait échouer `resolve`.
- Borne tangente à plusieurs termes : pente minimale par composante. Elle est vérifiée exacte contre une recherche exhaustive (240 cas, revue).
- `ATTACK_CUR_HP` et `ATTACK_LOSS_HP` ne sont pas log-concaves : seule la borne du coin s'applique.
- Sur les vraies données :
  - Teshar : `DMG (S1 ×8)`, avec l'avertissement « skill is ignored » ;
  - `nb12astar` en 20,5 s.

### Task 6: La recherche choisit artefacts et relique

**Files:** `src/search.rs`, `src/config.rs` (`artifact_weights`, critères d'artefact), `src/assign.rs` (adaptation au type `Build`), `src/report.rs` (adaptation minimale), `tests/search.rs`, `tests/assign.rs`

`best_build`, `any_build` et `Builds` prennent en plus les artefacts et les reliques du pool ;
`SearchOutcome::Found` rend un `Build`. Dans `Problem`, les deux artefacts deviennent les **deux
premiers niveaux** (slot 1 élément, slot 2 archétype) et la relique le **dernier** (après les 6
runes) : 9 niveaux, tous les `[_; 6]` / `[_; 7]` passent à 9 / 10. Ne passent que les
artefacts de l'élément et de l'archétype du monstre (`Bestiary::archetype`), jamais un
intangible ; un monstre qui n'est pas 6★, ou sans archétype, n'a que le candidat « aucun
artefact ». Chaque slot d'artefact et la relique ont toujours un candidat « aucun » (poids
négatifs du mode `neglect`).

Un candidat d'artefact a les `stats` de sa main et une `value` = objectif linéaire de sa main + le
poids `DMG` linéarisé de ses effets de dégâts (même conversion que `dmg_weights`, sur le build
actuel) + `artifact_weights` (1 = un roll max, `gear::roll_max`). Il ne compte ni pour les sets
ni pour les pièces : `set_bound` raisonne sur les slots de **rune** restants (pas `6 − k`). Le
terme dérivé reçoit les `DmgMods` des artefacts posés ; avant qu'ils le soient, sa borne prend, effet
par effet, le max des candidats restants. Dominance des artefacts, par slot : au moins autant sur
la main si une stat de main compte (poids, minimum, stat d'un terme dérivé), sur chaque effet de
`DmgMods` utile aux uses du monstre, et sur chaque effet à poids nommé ; `value` au moins égale.

La relique : un candidat par relique non dominée (même famille et stat lue, main et bonus au
moins égaux), avec la main comme `stats` ; `leaf` calcule le bonus exact (`relic_bonus` sur la
fiche de la feuille) et ses bornes prennent le bonus sur le max atteignable de la stat lue.

`TOML` : `artifact_weights = { "Life Drain" = 1 }` dans le `[[monster]]` (nom inconnu : erreur qui
liste les noms). L'énumération `Builds` reste exacte : `Hit` porte les 9 positions.

**Done when:** `tests/search.rs` vérifie qu'un artefact débloque un minimum `DMG` impossible
sans lui ; qu'un monstre 5★ n'a pas d'artefact ; qu'un intangible n'est jamais choisi ; que la
dominance garde l'optimum (même score qu'une recherche sans dominance sur une fixture) ; que la
meilleure relique sort ; tous les tests existants passent (builds identiques sans artefact ni
relique dans la fixture). Le temps de `nb12astar` est mesuré et noté en **Departures**.

**Departures:**
- Ordre des niveaux : les 6 runes (les plus étroites d'abord), **puis** l'artefact d'élément, l'artefact d'archétype et la relique. Avec les artefacts en tête, chaque paire relançait une recherche de runes sous un seuil plus bas ; après les runes, ils ne coûtent qu'aux feuilles. Un niveau d'équipement qui n'a que « aucun » disparaît.
- `Builds` rend chaque jeu de runes une fois, avec son meilleur équipement (une passe 1 sur les niveaux d'équipement à chaque feuille de runes) ; l'équipement est filtré par dominance même en énumération (`// ponytail:`, tâche 7).
- Noms :
  - `search::{GearPool { artifacts, relics }, Build { runes, artifacts, relic }, Build::with_loadout, GearPool::loadout, GearCriteria { archetype, named, dmg }, DmgLinear, build_score, with_loadout, Builds::ban_artifact, SearchStats::gear_candidates}` ; `BuildCriteria::gear` ;
  - `gear::{effect_id, effect_names, DmgMods::{plus, max}, RelicBonus::max, RelicStat::sheet}` ;
  - `derived::{relic_read, DerivedCriteria::{values_with, combat_stats_with}}` ;
  - `assign::{gear_pool, loadout, Assignment::{artifacts, relic}}` ; `MonsterEntry::artifact_weights`.
- `with_gear` disparaît : `build_score` = `objective` sur la fiche équipée plus la valeur hors fiche (effets d'artefact linéarisés, poids écrits, propriété de relique). `DerivedCriteria::gear` porte l'équipement **du build évalué** : en place après `resolve`, celui du build dans une `Assignment` ; la recherche l'ignore.
- Valeur d'un artefact : `DmgLinear::scale` × gain relatif de `DMG` qu'il apporte au build actuel privé de l'artefact de son slot ; un point de DMG% (Conquest) : gain relatif sur le build actuel sans relique. `artifact_weights` : poids ÷ `gear::max_roll` par point ; un effet sans roll max connu est refusé.
- Propriété de relique dans l'objectif : ses % de la base au poids de la stat, son DMG% au poids Conquest ; pas dans la fiche (un minimum d'ATK, DEF ou PV ne la voit pas, `// ponytail:`) mais dans `DMG`/`EHP`.
- `combat::fighters` avec un rapport : aucune propriété de relique (le rapport ne porte pas encore la relique du build), au lieu de celle en place (`// ponytail:`, tâches 7 et 9).
- Le `// ponytail:` du troisième artefact porté (`gear::equipped`) devient un simple commentaire : impossible en jeu, ce n'est pas un raccourci.
- Le terme dérivé ne calcule plus `DMG` sans minimum ni poids `DMG` (poids converti en poids de fiche).
- Mode équilibré : chacun garde l'équipement du mode priorité (`// ponytail:`).
- Le debug (`main.rs`) n'affiche pas encore `gear_candidates` (tâche 7).
- `nb12astar` : 19,8 et 20,1 s (21,3 s mesuré avant la tâche, même machine).

### Task 7: Exclusivité des artefacts, rapport et propositions

**Files:** `src/assign.rs`, `src/report.rs`, `src/lib.rs`, `src/main.rs` (`--debug`), `tests/assign.rs`, `tests/report.rs`

Le solveur exclut aussi les artefacts pris (ensemble à part des runes : les ids ne partagent pas
le même espace) ; la relique n'est jamais prise. `Assignment` gagne `artifacts` et `relic`.
`equipped_builds` (commande `current`) prend l'équipement en place.

Le rapport (`MonsterReport::{artifacts, relic}`) montre, par artefact : slot, main, effets
utiles (ceux qui ont compté dans le score), provenance (`Origin` comme les runes) et coût de
retrait par rang ; donneurs et coût total les comptent. La relique : nom (famille + stat lue),
niveau, main, bonus actif, « engraved » ou non. Texte et `result.json`.

`proposals = N` dans le `[[monster]]` (défaut 1) : après le solveur, sur le pool qui lui reste,
les N meilleurs builds dont la paire d'artefacts diffère de toutes les précédentes (proposition
k = meilleur build qui exclut au moins un artefact de chaque paire déjà sortie : recherches avec
artefacts bannis, au plus 2^(k−1) par proposition). Le rapport les liste avec `DMG`, `EHP` et
leurs artefacts ; seule la première est affectée.

**Done when:** deux monstres qui veulent le même artefact ne l'ont pas tous les deux ; le
rapport de la fixture montre provenance et coût d'un artefact pris à un autre monstre ;
`proposals = 3` donne 3 paires différentes, la première égale au build affecté.

**Departures:**
- Exactitude du mode priorité :
  - `Builds` garde « un jeu de runes, son meilleur équipement ». Quand un build échoue, le niveau cherche les autres équipements du même jeu (`best_build` sur ses 6 runes, artefacts écartés retirés du pool) et les mêle par score à l'énumération (`GearAlts`).
  - Seuls comptent les artefacts **disputés** : ceux qu'un suivant avec un minimum de PV, d'ATK, de DEF ou dérivé pourrait porter (`needs_artifacts`). Un suivant sans tel minimum passe aussi bien sans artefact.
  - Un échec dit quels artefacts éviter : ceux en cause dans la vérification en avance (`has_build` libère aussi les artefacts du niveau k, un à un, après les runes), sinon tous les artefacts disputés du build.
  - Chaque nœud (runes, artefacts écartés) ouvre un nœud par artefact à éviter : ensembles « au moins un de chaque échec », comme les propositions.
  - Au premier échec d'un jeu, une sonde essaie son meilleur build sans aucun artefact disputé. Si elle échoue, aucun équipement du jeu n'a d'issue. Si elle réussit, seuls les nœuds au-dessus de son score restent utiles.
  - `// ponytail:` et ligne de dette pour le pire cas (2^d nœuds, sonde qui double la recherche d'un jeu qui échoue pour ses runes).
- `Builds::ban_artifact` est retiré : il ôtait de la file le jeu de runes entier, alors qu'il reste permis avec un autre équipement, à un score plus bas que sa place. Les artefacts écartés par la vérification en avance passent par `GearAlts`. La règle d'exclusion de `has_build` devient « une seule pièce en cause » (rune ou artefact) au lieu d'« une seule rune qui va au suivant » ; l'état est prouvé sans issue dans les deux cas.
- `DeadEnd` et le témoin de `has_build` portent les artefacts. Un monstre sans build (repli, `Impossible` seul) garde ses artefacts en place encore libres, comme ses runes.
- Noms :
  - `search::artifact_fits` ;
  - `assign::{build_loadout, propose, Assignment::proposals: Vec<Build>}` ;
  - `config::{MonsterEntry::proposals: Option<u32>, ResolvedMonster::proposals}` (0 : erreur) ;
  - `report::{ArtifactReport, RelicReport, ProposalReport, Donor::artifacts}`, `MonsterReport::{artifacts, relic, proposals}`.
- `src/config.rs`, `src/search.rs`, `src/combat/fighters.rs` et `tests/combat_fighters.rs` sont touchés en plus ; `src/lib.rs` ne l'est pas (`assign::optimize` appelle `propose`).
- Propositions :
  - une paire n'est que ses artefacts : une paire sans artefact arrête les propositions, et une paire qui garde un artefact d'une précédente en ajoutant l'autre slot n'est jamais proposée (elle ne libère rien) ;
  - seuls les ensembles minimaux d'artefacts bannis sont cherchés ;
  - aux critères de l'affectation. Les autres gardent leurs builds : une proposition tient, contre leurs vitesses **finales**, les speed tunes et les équipes sans cut (à ennemis ou à boosts) que tient le build affecté (`proposal_speeds`, même règle que `rebalance`). Chaque recherche se fait par plage contiguë de vitesses permises, de sa vitesse sans runes (ou son minimum) à la plus grande qu'il atteint sur le pool restant, et le meilleur build de toutes les plages l'emporte ;
  - pas de propositions pour un `keep`.
- Rapport :
  - effets utiles = poids écrit, ou effet sans lequel `DMG` baisse quand `DMG` compte (poids converti `gear.dmg` ou minimum ; testé pour les trois) ;
  - `removal_cost` d'un artefact = son coût de retrait s'il est pris à un autre monstre, 0 sinon ;
  - le monstre paie ses artefacts perdus et ceux pris hors du groupe, comme les runes ;
  - « engraved » = déjà gravée sur ce monstre ;
  - les nouveaux champs JSON sont omis quand ils sont vides (un TOML sans artefact garde le même `result.json`).
- `combat::fighters` avec un rapport prend la relique du build (`MonsterReport::relic`) : la ligne de dette du simulateur est retirée.
- Lignes de dette retirées : « Artefacts non exclusifs », « `Builds` : un seul équipement par jeu de runes », « Simulateur avec un rapport : aucune propriété de relique ».
- `nb12astar` : 20,4 et 20,9 s (20,1 s avant la tâche, même machine). Mêmes runes qu'avant ; 18 artefacts, tous distincts (le score total baisse : plusieurs monstres partageaient le meilleur). `proposals = 3` sur Teshar : + 0,2 s.

### Task 8: Presets d'équipe

**Files:** `src/config.rs`, `src/assign.rs`, `src/report.rs`, `src/combat/fighters.rs`, `src/main.rs`, `tests/config.rs`, `tests/assign.rs`, `tests/report.rs`

`TeamEntry::preset` (vrai par défaut, `serde(default = "yes")`) et `Team::preset`. L'erreur
« already belongs to team » ne vaut plus que pour deux équipes **sans** preset. Une cible devient
(équipe, monstre) : `config::resolve` produit un `ResolvedMonster` par équipe du monstre
(`team: Some(index)`), avec le contexte de cette équipe (lead, Fight, cible, caps, uses), et un
seul sans équipe s'il n'est dans aucune.

`assign::optimize` découpe en couches : une par équipe en preset (ses membres seuls, pool
complet, exclusivité dans l'équipe), et la couche physique (monstres hors équipe et équipes sans
preset), qui garde exclusivité, donneurs et coût de retrait. Les couches tournent en parallèle
(rayon) ; dans une couche, `solve_priority` comme aujourd'hui. Un même monstre a donc un build
par équipe.

Rapport : `MonsterReport::team` ; une pièce d'une équipe en preset a l'origine `Preset`
(« preset »), sans coût ni donneur. `combat::fighters` cherche le build par (équipe, `unit_id`).
`PROGRESS` reste global (`// ponytail:` déjà en dette) : le libellé nomme la couche.

**Done when:** un monstre dans deux équipes en preset a deux builds qui peuvent partager une
rune ; deux membres d'une même équipe ne la partagent pas ; deux équipes sans preset qui
partagent un monstre donnent l'erreur ; une équipe en preset n'a ni donneur ni coût.

**Departures:**
- `TeamEntry` n'a plus `derive(Default)` : un `Default` écrit à la main met `preset: true` (un `..TeamEntry::default()` de la GUI ou d'un test donne une équipe en preset, comme à la lecture d'un TOML).
- Noms :
  - `ResolvedMonster::team: Option<usize>` (index dans `Config::teams`), `Team::preset`, `SpeedTune::team` (l'équipe qui l'écrit : une couche ne retient que ses tunes), `Assignment::team`, `MonsterReport::team: Option<String>` (omis hors équipe), `report::Origin::Preset` ;
  - interne : `config::TeamCopy` (cible avant son contexte d'équipe), `assign::layer`, `assign::tag`.
- `config::resolve` : `resolve_monsters` donne un `ResolvedMonster` par `[[monster]]` ; `resolve_teams` en clone un par (équipe, membre) puis un sans équipe pour chaque monstre hors de toute équipe. `Config::targets` reste dans l'ordre des `[[monster]]`, puis des équipes. Les vitesses fixes des `[[monster]]` valent pour chaque copie ; celles écrites dans un speed tune d'équipe, pour la copie de cette équipe. Un monstre listé deux fois dans une même équipe donne encore « already belongs to team ». Une équipe sans membre n'est plus un cas : aucune cible.
- Couches de `assign::optimize` : la physique (monstres hors équipe et membres des équipes sans preset ; elle ne s'ouvre que si elle a une cible), puis une par équipe en preset dans l'ordre du fichier, en parallèle (`par_iter`). Chacune reçoit un `Config` réduit (`layer` : ses cibles, ses équipes, leurs tunes) et passe par `solve_priority`, `rebalance` en mode équilibré et `propose`. `solve_priority`, `rebalance` et `propose`, appelés seuls, supposent des `unit_id` uniques dans `config.targets`. Sortie : la couche physique, puis les équipes en preset, chacune dans son ordre de traitement. `equipped_builds` reste trié par priorité, une entrée par cible.
- Rapport : les pièces d'un preset ont `Origin::Preset` (texte « preset », gris dans la GUI, absentes de « Runes to move ») ; coût de retrait 0, aucun donneur. Le groupe des donneurs n'est que la couche physique. Le titre d'une équipe nommée devient `Nom [équipe] — …` (aussi pour une équipe sans preset). `build_compared` et `TeamReport` retrouvent le build par (`unit_id`, équipe) ; un rapport sans `team` (tests) retombe sur le build hors équipe.
- Avertissements de `config::resolve` : nomment l'équipe de la copie (« Nom [équipe] ») ; `cap_acc` sans donjon n'avertit qu'une fois, si aucune équipe du monstre n'a de donjon.
- GUI : l'onglet Équipes ne grise un monstre d'une autre équipe que si les deux ont `preset = false`.
- Raid : un lead de raid s'applique à la copie de chaque membre de toute équipe `raid` (`// ponytail:` + ligne de dette).
- `combat::fighters` garde sa signature : l'équipe est déjà `entry`. Il cherche la cible par (index de l'équipe, `unit_id`) et le build du rapport par (nom de l'équipe, `unit_id`). `main.rs` n'a pas changé ; la GUI (`combat/editor.rs`, ids des sections et grilles du résultat) tient compte de l'équipe.
- `PROGRESS` : les libellés d'une couche en preset sont préfixés du nom de l'équipe (`tag`) ; les couches parallèles s'y écrasent (ligne de dette mise à jour).
- Fixtures et tests : `tests/fixtures/criteria.toml` (équipe `arena`) et `kept_monster_is_untouched_and_its_speed_binds` passent en `preset = false` : ils comptent sur l'exclusivité avec les monstres hors équipe et sur l'origine « already equipped ». Tests ajoutés dans `tests/config.rs` (une cible par équipe, erreur de partage), `tests/assign.rs` (deux builds qui partagent rune et artefact, deux équipes sans preset, couche physique et preset) et `tests/report.rs` (ni donneur ni coût, « preset »).
- `nb12astar` : 20,8 s (20,9 s avant la tâche, même machine) : les deux équipes (gb12, necro) sont deux couches en parallèle.

### Task 9: Le simulateur joue l'équipement et les PV

**Files:** `src/combat/engine.rs`, `src/combat/damage.rs`, `src/combat/fighters.rs`, `src/combat/plan.rs`, `src/combat/render.rs`, `src/config.rs`, `tests/combat_engine.rs`, `tests/combat_plan.rs`, `tests/combat_fighters.rs`

`Fighter::gear` porte les `DmgMods` et le bonus de relique de son build ; `combat::fighters`
prend les builds (de l'export ou d'un rapport) au lieu de relire les runes. Un skill à plusieurs
coups est **découpé coup par coup** : chaque coup lit les PV de la cible et du lanceur à ce
moment, applique 222/223/411 et ses dégâts en plus, et la cible peut mourir entre deux coups (les
coups suivants sur une cible morte sont perdus, `// ponytail:` si le jeu les reporte). Côté
ennemi : 214 retire de la CD ennemie, 305–309 et Resolute réduisent les dégâts reçus. Effet du
buff ATK (204, 226) appliqué au `ATK_UP` du porteur.

Sélecteur de PV : un tour de séquence peut finir par ` low` ou ` full` (`Teshar S2 -> Kuhn low`) ;
`PlannedTurn::hp`. `low` met le lanceur à `low_hp` % (de l'équipe, 30 par défaut) avant le coup,
`full` à 100 % ; sans suffixe, les PV simulés. `format_turn` le réécrit. Le rendu texte montre le
détail par coup.

**Done when:** un test fait mourir une cible au 2e coup d'un skill à 3 coups ; un test vérifie
qu'un artefact 224 ne joue pas sur un skill `aoe` ; un test `low` change les dégâts d'une formule
sur `ATTACK_CUR_HP_RATE` ; `cargo combat data/criteria-gb12teshar.toml --team gb12` tourne.

**Departures:**
- Noms codés :
  - `combat::FighterGear { mods: DmgMods, relic: RelicBonus }` et `Fighter::gear` ;
  - `HitLog::hits: Vec<u32>` (dégâts de chaque coup porté, leur somme est `damage`) ;
  - `PlannedTurn::hp: Option<HpState>` ;
  - `CombatPlan::low_hp: f64` (`config::DEFAULT_LOW_HP`, 30, ou le `low_hp` de l'équipe, borné à 0–100) : pas de `Team::low_hp`, le moteur ne lit que le plan ;
  - `combat::damage::Shot { slot, aoe, first }` ; `Attack::strike` est maintenant **un coup**, `Attack::hits()` donne leur nombre ;
  - `DmgMods::{atk_buff, received_from, atk_buff_value}` (`atk_buff` = 204 + 226).
- La formule d'un skill est **par coup** dans tout le dépôt (`damage::hit` la multiplie par les coups) : chaque coup évalue donc la formule avec `hits = 1` et les PV du moment, ; formule et multiplicateurs sont inchangés, mais l'arrondi se fait désormais **par coup** (le total d'un skill peut être jusqu'à `coups − 1` plus bas, et la marque ×1,25 est aussi arrondie par coup). Ce n'est pas un « formule / coups ».
- La CD de première attaque (411) compte sur le premier coup de chaque cible, y compris pour une AoE.
- Seuls les coups alliés sont découpés ; un coup ennemi garde tous ses coups ensemble (`Attack::strike_enemy`). Les réductions (305–309 de l'élément de l'ennemi, Resolute) s'ajoutent et multiplient le coup avant la marque ; 214 retire de la CD de l'ennemi.
- ATK↑ vaut `floor(50 × (1 + x / 100)) / 100` sur le porteur, pour le simulateur ; `DMG` de l'optimiseur garde ×1,5.
- `low` lit les PV du lanceur à `low_hp` % (arrondis, au moins 1), `full` à 100 %, pour les coups du tour seulement (skill et passif) : ses PV simulés ne changent pas (`Battle::hp_override`).
- Le slot du skill compte aussi pour un passif qui fait des dégâts (CD de slot, 411 sur l'AoE de Teshar).
- Combattants d'un rapport : artefacts retrouvés par id dans le `Account` ; la relique vient de `combat_stats_with` comme avant.
- GUI : le suffixe ` low` / ` full` fait l'aller-retour dans l'éditeur (`PlannedTurn` cloné), la frise écrit le détail par coup ; la bascule est la tâche 11.
- 3 lignes de dette ajoutées (coups perdus et 411, coups ennemis, ATK↑) ; « Le simulateur ne joue pas l'équipement » retirée, les deux autres mises à jour.
- Tests : `tests/combat_engine.rs` (mort au 2e coup, 224 hors AoE, slot/411/222/223, élément et Conquest, `low`, ATK↑, réductions ennemies), `tests/combat_plan.rs` (suffixe, `low_hp`), `tests/combat_fighters.rs` (équipement de l'export et du rapport). `cargo combat data/criteria-gb12teshar.toml --team gb12` tourne (6 s) : toutes les vagues nettoyées.

### Task 10: La contrainte de kill dans le solveur

**Files:** `src/assign.rs`, `src/lib.rs`, `src/report.rs`, `tests/assign.rs`

Une équipe dont le donjon a au moins une `[[team.wave]]` avec des tours est **vérifiée** : dès
que tous ses membres de la couche ont un build, ses vagues sont simulées (`combat::simulate`,
fighters tirés des builds posés). Un échec rejette le build du dernier membre posé : le solveur
passe au suivant (énumération `Builds`), puis revient en arrière comme aujourd'hui. Le dernier
niveau, qui ne fait aujourd'hui qu'un `best_build` par plage de vitesses, énumère quand son
équipe est vérifiée. Les résultats de simulation se mémorisent par jeu de builds de l'équipe.

Sans aucun jeu qui passe, repli d'aujourd'hui (meilleur build) et le rapport porte l'échec de la
simulation sur le build retenu : « missing 4 210 damage on Kuhn » (le `Failure::Missing` du
simulateur). `solve_priority` reçoit ce qu'il faut pour simuler (étages, skills, plans) depuis
`compute` ; sans skills chargés, pas de vérification et un avertissement. Le mode équilibré ne
vérifie pas (`// ponytail:` et dette).

**Done when:** sur une fixture où le meilleur build ne tue pas, le solveur prend le suivant qui
tue ; sans build qui tue, le rapport dit ce qui manque ; le temps de `nb12astar` est mesuré et
noté en **Departures** (au-delà de 2× le temps de base : ligne de dette).

**Departures:**
- Noms codés :
  - `assign::{KillCheck { skills, teams }, KillCheck::new(raw, config, bestiary, skills, dungeons), Verified { plan, floor, names, members, lead_cr }, settle_kill}`, `Assignment::kill: Option<String>`, `report::TeamReport::kill` ;
  - `combat::{Member { name, position, lead_cr }, fighter, assemble, team_members, simulate_bound}` : `fighter` donne le combattant de n'importe quel build (runes + critères d'une `Assignment`), `fighters` s'en sert sans rapport ;
  - `PlannedTurn::no_kill`, `Failure::Overkill { actor, target }` (décidé avec l'utilisateur pendant la revue).
- Signatures : `optimize(account, config, kill: Option<&KillCheck>)` et `solve_priority(account, config, kill)` ; les tests passent `None`.
- Fichiers en plus : `src/combat/{fighters,engine,mod,plan,passives}.rs`, `tests/report.rs` (champ `kill`), `tests/combat_engine.rs`, `tests/combat_plan.rs`, `docs/dette-technique.md`.
- Suffixe ` no_kill` d'un tour de séquence, combinable avec ` low` / ` full` dans n'importe quel ordre (`Prilea S1 -> Golem 1 no_kill`, `Teshar S2 -> Kuhn low no_kill`) :
  - `format_turn` l'écrit après le sélecteur de PV, et l'éditeur de la GUI le garde (il clone le tour) ; la case est pour la tâche 11 ;
  - au simulateur, si le skill du tour tue sa cible (en AoE : un ennemi de la vague), la vague échoue : `Overkill`, « Prilea killed Golem 1 too early ». Le passif déclenché après n'est pas concerné ;
  - au solveur, `Overkill` met en cause ceux qui frappent (le lanceur, et ceux qui ont trop peu frappé avant lui) ;
  - README : tâche 12.
- Verdict au rapport : posé par `optimize` (`settle_kill`) après `rebalance`, dans les deux modes, sur chaque membre de l'équipe ; `report::build` le reprend dans `TeamReport::kill`. Texte « wave 2: missing 4 210 damage on Kuhn » (vague en tête, plusieurs objectifs séparés par des virgules), sinon le texte de l'échec ; « not simulated: X has no build » si un membre n'a pas de build. Rendu texte : « Floor not cleared: … ».
- Quand : à la pose du dernier membre de l'équipe parmi les niveaux ; un membre fixé (`keep`, `neglect` gardé) compte avec son build en place ; une équipe dont un membre n'a aucun build n'est pas vérifiée. Le dernier niveau énumère (`Builds` + `GearAlts`) quand il clôt une équipe vérifiée.
- Membres en cause d'un échec (`Verdict::blame`) :
  - `Invalid` et `NoSkill` ne dépendent d'aucun build : l'équipe cesse de contraindre ;
  - `Missing` dans des vagues toutes `one_shot` : ceux qui ont fait des dégâts (l'ordre suivait la séquence, aucun ennemi n'a joué). Si le dernier posé n'en est pas, la recherche revient au dernier membre en cause (`Solver::jump`) ; s'il n'y a que des monstres fixés, l'équipe cesse de contraindre ;
  - tout autre échec (`OrderMismatch`, `Cut`, `AllyDied`, `OnCooldown`, `NoPriority`, `Stalled`) : tous les membres, la vitesse et la survie de chacun comptent.
- **Borne** (en plus du plan) : sans elle, `criteria-gb12teshar.toml` tourne plus de 3 min. Les Medium Crystals de la vague 1 survivent à tous les builds de Prilea, dernier niveau, qui les énumère tous avant de rendre la main aux niveaux du dessus.
  - À chaque niveau d'une équipe vérifiée, `Solver::bound_ok` simule l'équipe avec ses membres posés et, pour les autres, un combattant optimiste. Ce combattant prend chaque stat (PV, ATK, DEF, SPD, CR, CD) à son maximum sur tout le pool, une recherche par stat au début de la couche, ainsi que les effets d'artefacts et la propriété de relique au maximum.
  - `combat::simulate_bound` joue la première vague calculée seulement : séquence dans son ordre, sans ticks ni ennemis, CD 222 et 223 en entier, et un tour ` no_kill` qui ne fait pas tomber ses cibles sous 1 PV (un vrai build qui passe ne les tue pas non plus).
  - La borne ne dit rien dans trois cas : un tour à cible unique vise un ennemi déjà mort (en vrai, plus faible, il l'aurait touché et son passif serait parti) ; un ennemi meurt au tour d'un autre que le porteur d'un passif remis à zéro par un kill (Tempest) ; une condition de priorité (`if def_break`) est lue sur un ennemi déjà mort ; un skill joué lit les PV actuels de la cible.
  - Si l'objectif survit même ainsi, le build (ou tout le niveau) est rejeté sans chercher les suivants, et la recherche revient au dernier membre posé qui a frappé.
  - Une première version (ordre seul, toutes les vagues) était fausse : passif perdu sur une cible tuée plus tôt, état reporté d'une vague nettoyée plus vite. Elle a été refaite à la revue.
  - `// ponytail:` et ligne de dette pour ce qui reste supposé : formules monotones, et un kill plus tôt au tour du porteur de Tempest sans coût (un déclenchement plus tard pourrait profiter d'un DEF↓).
- Exactitude de `GearAlts` (tâche 7) :
  - un membre d'équipe vérifiée dispute tous ses artefacts **et** toutes les reliques ;
  - un suivant membre d'une équipe vérifiée compte comme ayant besoin d'artefacts ;
  - les nœuds écartent des pièces (`Piece::{Artifact, Relic}`) ;
  - la sonde ne prouve rien pour un membre d'équipe vérifiée : sautée ;
  - `has_build` reste une condition nécessaire, sans simulation.
- Repli : le monstre bloqué n'est plus soumis ni à la simulation de tours ni à la contrainte de kill de son équipe. Un saut qui vise un niveau déjà posé pour de bon (repli) désactive l'équipe et le niveau réessaie.
- `compute` : `KillCheck` est construit si les skills et les donjons sont chargés (`run` seulement, pas `current`). Sinon, avertissement « skills not loaded: the teams' waves are not simulated », en pratique inatteignable : des tours chargent les skills, et un cache absent est une erreur.
- Mode équilibré : pas de vérification, verdict au rapport (`// ponytail:`).
- 4 `// ponytail:` ajoutés en plus de ceux du plan :
  - équipements sur-ensembles jamais essayés ;
  - dominance de l'équipement au score (411, CD d'un passif) ;
  - borne (première vague seulement, formules monotones, Tempest) ;
  - propositions non simulées.

  Ils ont 5 lignes de dette, et la ligne « sans solution complète » est mise à jour.
- Vraies données :
  - `criteria-gb12teshar.toml` : les meilleurs builds ratent la vague 1 (Medium Crystals à 10 463 PV chacun : le passif *Tempest* n'est pas dans `DMG`). Avec la contrainte, Teshar 213,6 → 211,3, Luna 181,2 → 179,7, Homunculus 169,3 → 168,7, et `cargo combat … --team gb12 --build` nettoie les 4 vagues ;
  - `criteria-gb12teshar-nb12astar.toml` n'a pas de `[[team.wave]]` : rien n'y est vérifié.
- Temps (release, même machine, binaire de la tâche 9 entre parenthèses) :
  - `nb12astar` : 20,0 s (19,9 s) ;
  - `gb12teshar` : 1,5 s (1,0 s ; les 6 recherches par membre de la borne). Avec ` no_kill` sur les tours `Prilea S1` (copie hors dépôt) : 1,5 s, mêmes builds. La borne rejette les 90 premiers builds de Teshar (les Crystals survivent même avec les autres au mieux).

  Pas de ligne de dette de temps.
- Tests :
  - `tests/assign.rs` :
    - le build suivant qui tue, comparé à l'énumération ;
    - le repli et le texte du rapport ;
    - un artefact cédé ;
    - la borne qui rejette un build de tête ;
    - deux membres, le dernier posé sans dégâts, comparé à une recherche exhaustive des couples (le vrai simulateur seul décide, sans préfiltre par la borne) ;
    - un membre sans dégâts entre deux qui frappent (il doit céder une rune), comparé aux triplets ;
    - `NoSkill`, qui arrête la vérification ;
  - `tests/combat_engine.rs` : `Overkill` ; la borne muette sur une cible morte, utile avec ` no_kill` (Tempest se déclenche) ; muette sur une condition lue sur un ennemi mort ;
  - `tests/combat_plan.rs` : aller-retour de ` no_kill`.
- GUI : `TeamReport::kill` n'est pas encore affiché (tâche 11).

### Task 11: GUI

**Files:** `gui/src/result/cards.rs`, `gui/src/result/mod.rs`, `gui/src/combat/editor.rs`, `gui/src/combat/timeline.rs`, `gui/src/teams/` (case preset), `gui/src/monsters/` (champs `hp`, `proposals`)

Cartes de résultat : deux lignes d'artefacts (main, effets utiles, provenance ou « preset ») et
une ligne de relique ; les propositions sous la carte, repliées. Éditeur de combat : une bascule
PV pleins / bas / simulés sur chaque tour de séquence (écrit le suffixe de la tâche 9). Équipe :
une case « preset » et le champ `low_hp`. Monstre : `hp` et `proposals`. Un monstre dans deux
équipes affiche une carte par équipe, titrée du nom de l'équipe.

Ajouts décidés pendant l'exécution :
- **Le verdict de kill.** `TeamReport::kill` s'affiche sur la vue d'équipe du résultat (« Floor not cleared: … », en rouge).
- **Les bascules de tour.** L'éditeur de combat a une bascule `no_kill` par tour (tâche 10), à côté de la bascule PV.
- **Les skills au max (demande de l'utilisateur, 2026-12-13).**
  - Le simulateur compte chaque skill allié au **niveau max**, dégâts **et cooldown** : `combat::fighters` et le moteur lisent le cooldown à `max_level`, plus au niveau de l'export.
  - Un skill qui n'est pas au max dans l'export porte un **avertissement visuel** :
    - un badge orange « S3 lv 3/4 — simulated at max » sur ses tours dans la frise GUI ;
    - une ligne d'alerte dans le texte de `swrayon combat` ;
    - dans le rapport, `MonsterReport::skills_not_max` (« S3 3/4 »), affiché sur la carte du monstre.
  - Les ennemis gardent leur niveau.

**Done when:** `cargo gui` s'ouvre sur `criteria-gb12teshar.toml`, les cartes montrent les
artefacts et la relique, et la bascule PV réécrit le TOML ; un test vérifie qu'un skill allié
au niveau 1 joue avec le cooldown du niveau max et que l'avertissement sort ; `cargo tr` passe.

### Task 12: Docs

**Files:** `README.md`, `CONTEXT.md`, `docs/artefacts-reliques.md`, `docs/simulateur-combat.md`, `docs/piste-simu-optimiseur.md`, `docs/piste-artefacts.md`, `docs/ehp-degats.md`, `docs/dette-technique.md`, `criteria.example.toml`

La fiche passe au statut « codé » avec les choix de l'interview (formule, crit en donjon, `DMG`
sur les séquences, contrainte de kill, sélecteur de PV, propositions) et les temps mesurés. La
piste simulateur → optimiseur passe à « faite ». README : syntaxe TOML (`preset`, `low_hp`,
`hp`, `proposals`, `artifact_weights`, suffixe `low`/`full`). `criteria.example.toml` en montre
un exemple. Vérifier que chaque `// ponytail:` ajouté par les tâches 1 à 11 a sa ligne de dette.

**Done when:** `grep -rn "ponytail:" src gui/src` ne montre aucun raccourci nouveau sans ligne
dans `docs/dette-technique.md` ; les liens des fiches touchées marchent.

**Departures:**
- Fiche `artefacts-reliques.md` : statut « codé », section « Décidé à l'interview », ordre de la recherche (runes, puis artefacts, puis relique) et temps mesurés. Amendement ajouté à l'ADR 0001 au lieu de le réécrire.
- Pistes : `piste-artefacts.md` « faite », `piste-simu-optimiseur.md` « faite » (la contrainte de kill, pas le « minimum `DMG` calculé » d'origine).
- README : un tableau des options TOML (`preset`, `low_hp`, `hp`, `proposals`, `artifact_weights`, suffixes ` low` / ` full` / ` no_kill`) et la consigne de relancer `cargo bestiary` une fois (archétype).
- `criteria.example.toml` : exemple commenté. Aucun test ne le lit ; vérifié à la main avec une copie décommentée passée à `config::read` (test jeté, non gardé).
- Dette : deux lignes ajoutées, « `DMG` ignore les dégâts des passifs » (avec un `// ponytail:` sur le filtre `!s.passive` de `config.rs`) et « Relique Conquest dans le DMG% additif » (la fiche renvoyait déjà à la dette ; `// ponytail:` ajouté dans `gear.rs`). Les autres `// ponytail:` de la branche avaient déjà leur ligne ; aucune ligne ne renvoie à une tâche de ce plan.
- `ehp-degats.md` : `1140 + 3,5` remplacé par `1142 + 3,572` ; la ligne des sources garde la formule du wiki, datée.

### Task 13: Limite de temps et arrêt du calcul

**Files:** `src/search.rs`, `src/assign.rs`, `src/config.rs`, `src/lib.rs`, `src/main.rs`, `src/report.rs`, `gui/src/jobs.rs`, `gui/src/top_bar.rs` (ou là où le calcul se lance), `tests/assign.rs`

Demande de l'utilisateur, 2026-12-13. `time_limit = 10` (minutes, `CriteriaFile::time_limit:
Option<f64>`, absent = sans limite) et `--time-limit <min>` en CLI, qui l'emporte. Un arrêt
global, sur le modèle de `search::PROGRESS` (`search::STOP` : drapeau + échéance), est lu dans
les boucles chaudes de la recherche (par paquets, comme la progression) et dans le solveur.
À l'arrêt, le calcul **rend le meilleur trouvé** : une recherche en cours rend son meilleur build
de la passe 1 (sans passe 2), l'énumération s'arrête, le solveur pose ce qu'il a ; un monstre
qu'on n'a pas encore cherché ressort sans build (« stopped before its search »). Le rapport
porte un avertissement « run stopped after N min: not proven optimal » et marque chaque monstre
touché. La GUI a un bouton **Stop** pendant le calcul, qui lève le même drapeau, et un champ
« time limit (min) ». En CLI, Ctrl+C reste un arrêt brutal (pas de nouvelle dépendance pour
intercepter le signal : `// ponytail:` et dette).

**Done when:** un test lève le drapeau pendant un calcul et reçoit un rapport avec le meilleur
trouvé et l'avertissement ; un test avec une échéance passée s'arrête aussitôt ; sans limite, les
résultats ne changent pas (`cargo tr`).

**Departures:**
- Noms codés :
  - `search::{STOP: Stop, Stop::{begin_run(Option<f64>), request_stop, stopped, end_run}, STOPPED_REASON}` ; `Stop::stop_after_checks(n)` (caché, pour les tests : le n-ième contrôle lève le drapeau) ;
  - `Assignment::stopped`, `MonsterReport::stopped`, `Report::stopped: Option<String>`, `CriteriaFile::time_limit` ;
  - `compute(…, time_limit: Option<f64>)` : le dernier argument l'emporte sur le TOML ; il pose et retire le drapeau (`begin_run` / `end_run`, aussi sur les chemins d'erreur) ; `current` n'a pas de limite.
- Contrôles : la DFS lit `STOP` tous les 1024 nœuds (`State::ticks`) et au début de chaque branche ; `solve` et `next_batch` à chaque branche ; la passe 2 est sautée ; `Builds::next` ne rend plus rien (un paquet interrompu n'est pas dans l'ordre : jeté) ; `any_build` et `find_best` rendent aussitôt (`NoBuild { "stopped before its search" }`, jamais `Impossible`, pas de relances).
- Solveur : `try_place_from` rend `true` sans rien poser (niveau k et suivants sans build) ; `solve_priority` leur donne `NoBuild "stopped before its search"` et leurs runes en place encore libres ; le mode équilibré et `propose` sautent. Un monstre dont le build a été posé à l'arrêt ou après est marqué `stopped` (rapport : « Search stopped: not proven optimal »).
- Rapport : `Report::stopped` = « run stopped after 6 s: not proven optimal » (durée écoulée à l'arrêt, en s sous la minute), première ligne du rendu texte (« Warning: … », pas dupliqué dans `Computed::warnings`) et bandeau orange de l'onglet Résultat.
- Mesuré sur `nb12astar` (release, `--time-limit 0,1`) : arrêt à 6,0 s pile, 3 monstres sur 10 sans recherche ; sans limite 20,45 s (20,0 s avant), résultats inchangés.
- GUI : bouton Stop à côté de Compute pendant un travail (sans effet sur le téléchargement du bestiaire) ; champ « Time limit » (0 = aucune) dans la ligne des réglages, écrit `time_limit` au TOML.
- CLI : `--time-limit <minutes>` sur `run` et `current`.
- Tests dans `tests/stop.rs` (un binaire à part : le drapeau est global au processus, les tests s'y sérialisent par un verrou) au lieu de `tests/assign.rs`, où un arrêt tomberait sur les recherches des autres tests en parallèle. Les fixtures sont trop vite résolues pour qu'une horloge tombe en cours de recherche : l'arrêt « pendant » passe par `stop_after_checks`, déterministe. `tests/config.rs` : aller-retour de `time_limit`.
- Arrêt pendant l'énumération d'un niveau : le meilleur build obtenu et pas écarté (`in_hand`) est posé, marqué `stopped` ; seuls les monstres jamais cherchés ressortent « stopped before its search ». `propose` et le mode équilibré sautent toujours (pas de dette propre : sans effet sur le build affecté).
- Dette : 2 lignes (état global, Ctrl+C).

### Task 14: Focus de stats obligatoire

**Files:** `src/config.rs`, `tests/config.rs`, `tests/fixtures/criteria.toml`, `data/criteria-*.toml`, `criteria.example.toml`, `README.md`, `CONTEXT.md`, `gui/src/monsters/`, `gui/src/` (blocage du calcul)

Demande de l'utilisateur, 2026-12-13. Chaque `[[monster]]` en `optimize` doit porter `focus =
"DMG" | "EHP" | "SPD" | "mixed"` (`MonsterEntry::focus: Option<Focus>`, `snake_case`/majuscules
comme les noms de stats). Le focus pose des poids par défaut : `DMG` → `DMG = 3` ; `EHP` →
`EHP = 3` ; `SPD` → `SPD = 1` ; `mixed` → `DMG = 1`, `EHP = 1`, `SPD = 1`. Un poids écrit dans
`weights` remplace celui du focus pour sa stat, les autres poids du focus restent. Sans focus en
`optimize` : erreur « [[monster]] X: missing focus (DMG, EHP, SPD or mixed) ». `keep` et
`neglect` n'en ont pas besoin. Les TOML du dépôt (`data/criteria-*.toml`, fixtures, exemple)
reçoivent un focus déduit de leurs poids actuels (`DMG` si un poids `DMG`, etc.), sans changer
leurs résultats. GUI : le focus se choisit à l'ajout d'un monstre et se modifie dans l'onglet
Monstres ; le calcul est bloqué, avec un message, tant qu'un monstre `optimize` n'en a pas.

**Done when:** un TOML sans focus est refusé avec le message ; chaque focus donne ses poids,
surchargés par `weights` ; les TOML du dépôt se résolvent et donnent les mêmes builds qu'avant.

**Departures:**
- `Focus` se lit aussi en minuscules (`"dmg"`, `"ehp"`, `"spd"`) ; `mixed` s'écrit `"mixed"`.
- `MonsterEntry::effective_weights()`, `effective_rune_mode()` et `missing_focus()` ajoutés ;
  `CriteriaFile::needs_skills` lit les poids effectifs (un focus `DMG` ou `mixed` demande les
  skills).
- Focus `DMG`/`mixed` sans skill de dégâts : l'erreur d'aujourd'hui (`DMG without a supported
  damage skill` ou skills absents), sans repli (dette).
- Le focus s'applique aussi à un monstre `keep`/`neglect` qui en écrit un ; il n'en a pas besoin.
- TOML du dépôt : focus déduit des poids écrits (`DMG` si un poids `DMG`, sinon `SPD`) ; un poids
  écrit remplace celui du focus, donc les poids ne changent pas. Fixture `Pyro` et tests sans
  poids `SPD` : `SPD = 0` écrit. Mêmes builds avant/après sur `gb12teshar`, `gb12teshar-nb12astar`
  et `r5` (`run` et `current`) ; `agrius` : monstre absent du compte, avant comme après.
  `data/criteria-punisher.toml` non touché (l'utilisateur l'édite).
- GUI : champ `App::new_focus` (choix avant « Add »), liste déroulante « Focus » dans l'identité,
  marque « no focus » dans la liste ; Compute grisé avec le message et les noms.
- **Retiré le 2026-12-13** (demande de l'utilisateur) : plus de `focus`, seuls les `weights`
  écrits comptent. Reste obligatoire : au moins un poids non nul en `optimize` (« no weight ») ;
  les `focus` des TOML sont devenus des poids écrits (Talia de `punisher` : `DMG = 3`).

---

## Handoff (2026-12-13)

Pour reprendre sans relire la conversation : ce plan (Global Constraints + **Departures** de
chaque tâche) décrit le code tel qu'il est. La fiche `docs/artefacts-reliques.md` porte les
décisions, `docs/dette-technique.md` les raccourcis.

**État.**
- Les tâches 1 à 14 sont faites, commitées et poussées sur `feat/artefacts-reliques`.
  - Dernier commit de code : `b1a2d50` (focus).
  - `main` a été fusionné dans la branche en `3a92838`.
- Le dépôt principal `/home/dev/work/swrayon` est sur cette branche ; le worktree est supprimé.
- **Pas de PR ouverte** : `gh pr create --base main --head feat/artefacts-reliques` (ou le skill `git:make-pr`).
- Chaque tâche a eu une revue `rust-reviewer`, sauf les tâches 12 (docs), 13 (arrêt) et 14 (focus), vérifiées par les tests seulement.
- La GUI n'a jamais été regardée à l'écran.

**Ce qui reste.**
- **`data/criteria-punisher.toml`** est en cours d'édition par l'utilisateur (non commité). Il est refusé tant que ses monstres `optimize` n'ont pas de focus : `focus = "DMG"` pour Julie, Shaina, Sabrina et Talia ; Icaru est `keep`.
- Vérifier la GUI (`swrayon-vnc` recompile depuis la branche) :
  - cartes artefacts / relique / propositions / verdict de kill ;
  - bascules PV et `no_kill` ;
  - badges « simulated at max » ;
  - bouton Stop et limite de temps ;
  - focus obligatoire.
- Revoir les seuils `min DMG` des TOML : la formule swcalc baisse `DMG` d'environ 15 %.
- Ouvrir la PR après le feu vert de l'utilisateur.

**Points à surveiller.**
- **Archétypes** : `data/bestiary.json` a été rafraîchi le 2026-12-12 (`cargo bestiary`). L'ancien cache est sauvegardé dans le scratchpad de la session (perdu au redémarrage).
- **Passifs** : `DMG` ignore les passifs (Tempest de Teshar). La contrainte de kill les compte via le simulateur (dette).
- **Contrainte de kill** :
  - la borne optimiste a deux hypothèses documentées en dette ;
  - un échec que la borne ne voit pas (allié mort, cut, ordre) peut faire explorer longtemps : la limite de temps (`time_limit`) sert de garde-fou.
- **Presets** : `preset = true` par défaut ; les runes ne sont plus exclusives entre équipes sauf `preset = false`.
- **Skills des alliés** : ils jouent au niveau max (dégâts et cooldown), avec un avertissement quand l'export est plus bas.
- **Temps** : `nb12astar` ≈ 20,5 s (28 s avant le chantier), `gb12teshar` ≈ 1,5 s.
- **Quotas** : la limite d'usage de 5 h a coupé trois fois un agent. Le travail était conservé : reprendre l'agent avec `SendMessage` plutôt que d'en relancer un.

**Reprendre.**
- `cargo tr` (tests release), `cargo clippy --workspace --all-targets -- -D warnings`.
- `cargo opt data/criteria-gb12teshar.toml` et `cargo combat data/criteria-gb12teshar.toml --team gb12 --build`.
- `src/main.rs` contient un octet CR littéral dans un commentaire : ne pas le réécrire avec un outil qui normalise les fins de ligne.
