---
name: add-team
description: Add a new team to a swrayon criteria TOML by interviewing the user — dungeon, members, role of each monster (nuker, debuffer, healer, booster, filler), turn order and boosts, EHP minimums — then write the [[monster]] and [[team]] blocks, check them with `swrayon current` and offer to run the optimizer. Triggers — "add a team", "nouvelle équipe", "ajoute une team", "/add-team".
---

# Add a team

Interview, then write. Never write the TOML before the user has seen the blocks.
Decisions behind this skill: `docs/skill-ajout-equipe.md`.

## 0. The criteria file

- Use the path given as argument; otherwise list `data/*.toml` and ask which one (or a new
  `data/criteria.toml`, started from `criteria.example.toml` without its example monsters).
- Read it. Note the existing `[[monster]]` names, their highest `priority`, and the members of
  every `[[team]]`: a monster belongs to **one team at most**.
- Keys are written in English (`[[monster]]`, `name`, `priority`, `weights`…). An old file
  with French keys (`[[monstre]]`, `nom`…) still loads; append in English anyway.

## 1. The team

One `AskUserQuestion` round, a recommendation on each question:

- **Content**: `dungeon` (default), `arena`, `guild`, `general` or `raid`. It decides which
  lead applies. In `raid`, the leads of every `raid` team apply to every raid member (Rift Raid),
  and `cap_crit` aims at 100 % minus the lead CR (neutral boss, no dungeon needed).
- **Dungeon** (dungeon content only): the exact floor name from `data/dungeons.json`
  (`"Giant's Keep B12"`, `"Necropolis B12"`, `"Dragon's Lair B12"`…). If the file is missing,
  tell the user to click "Update the bestiary" in the GUI or run `cargo bestiary`. The dungeon
  fills the enemy speeds, the damage target and the accuracy/crit caps by itself.
- **Members, left to right** as placed in game, and **the lead** among them.
- **Team name**: short (`gb12`, `necro`).

Check every member name against `data/bestiary.json` (case-insensitive, awakened name). If the
export holds several copies of a monster, the run will say so and list the `unit_id`s: ask which
one and write `unit_id`.

If a member is already in another `[[team]]`, stop and ask: move it, or pick another monster.
If it already has a `[[monster]]` block, reuse that block instead of writing a second one.

## 2. The role of each monster

Ask the role of **each member**, one question per monster (`AskUserQuestion`, up to four per
call). Options: `nuker`, `swift nuker` (plays first and hits), `debuffer`, `other support`; a
follow-up for `other support` offers `healer`, `booster` (ATB boost) and `filler`.

Each role sets these criteria by default:

| Role | phenotype / slot 2 | weights | caps |
|---|---|---|---|
| nuker | `phenotype = "nuker"` | `DMG = 3` | `cap_crit = true` |
| swift nuker | `phenotype = "swift_nuker"` | `DMG = 3, SPD = 1` | `cap_crit = true` |
| debuffer | `slot2 = ["SPD"]` | `SPD = 2, EHP = 1` | `cap_acc = true` if the user says yes |
| healer | `slot2 = ["SPD"]` | `EHP = 2, SPD = 1` | — |
| booster | `slot2 = ["SPD"]` | `SPD = 3, EHP = 1` | — |
| filler | `phenotype = "trash"` | — (no stat at all) | — |

- **Nukers and swift nukers always get `cap_crit = true`**, without asking: the CR for 100 %
  crit against every enemy of the dungeon (lead CR and +15 with element advantage on all of
  them counted). Drop it only if the user asks.
- **Fillers get nothing**: `phenotype = "trash"`, no `min`, no `weights`, no cap.
- **Ask each debuffer** whether to cap its accuracy (recommended: yes). Yes writes
  `cap_acc = true`: ACC = max enemy RES − 15 (55 in GB12 and Necro B12).
- With a cap set, offer `cap_boss = true` when the user only cares about the boss (the boss's
  RES and element instead of the worst enemy's).
- **A capped stat is never written by hand**: no `CR` in `min` or `weights` with `cap_crit`, no
  `ACC` with `cap_acc`. The cap sets the minimum and a weight that stops at the cap; a written
  minimum above it would win and ask for useless stat. When reusing an existing `[[monster]]`
  block that has one, offer to remove it.
- `DMG` needs a damage skill: if the run says "DMG without a supported damage skill", ask which
  skill slot hits (`skill = 3`) or drop `DMG` for `ATK = 1, CD = 1`.
- Sets: ask once for the whole team ("sets per monster? empty = free"), e.g. `[["Rage"]]`,
  `[["Violent"], ["Swift"]]`. A combination never needs more than 6 runes.

## 3. Survival

One free-text question: a minimum EHP per monster, e.g. "Lushen 50k, Bella 60k" (empty = none).
EHP is the SWOP one, on the sheet: HP × (1140 + 3.5 × DEF) / 1000. Write `min = { EHP = 50000 }`.

## 4. Turn order and boosts

- Ask the **turn order wanted** (default: the members left to right). Write the chain
  `speed_tune = ["A >= B", "B >= C", …]`: equal speeds are broken by position, so no gap is
  needed. Offer `"A >= B + 3"` when the user wants a margin.
- **ATK buff**: does a member put "Increase ATK" on the team? Yes writes `atk_buff = true`
  (+50 % of the total combat ATK, counted in `DMG`).
- For each **booster**: whom does it boost? `"Teon -> Teshar"` or `"Teon -> all"`.
- Do not write `enemies`: the dungeon gives them.

## 5. Priorities

Default: nukers first (in turn order), then supports, then fillers, numbered after the highest
existing `priority`. Show the list, let the user reorder. Fillers need no priority.

## 6. Write

Show the blocks first, then append them to the file:

```toml
[[monster]]
name = "Lushen"
priority = 9
phenotype = "nuker"
cap_crit = true
sets = [["Rage"]]
min = { EHP = 50000 }
weights = { DMG = 3 }

[[team]]
name = "gb12"
content = "dungeon"
dungeon = "Giant's Keep B12"
lead = "Lushen"
members = ["Bella", "Lushen", "Jamire"]
speed_tune = ["Bella >= Lushen", "Lushen >= Jamire"]
boosts = ["Bella -> all"]
```

## 7. Check, then offer the run

- Run `cargo current <toml>` (no search, a few seconds): it parses the file, resolves every
  name, the dungeon and the caps. Fix any error with the user and run it again.
- Show the "Warning:" lines it prints (a skill hitting max HP without a dungeon, a cap without a
  dungeon…).
- Offer `cargo opt <toml>` (or the Compute button of the GUI). It can take from seconds to a
  minute or two when many minimums are tight (100 % crit, capped accuracy).
