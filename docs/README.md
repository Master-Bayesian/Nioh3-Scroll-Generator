# Documentation guide

`docs/` holds the repository's public documentation.

- [Engineering discipline](engineering/ENGINEERING_DISCIPLINE.md) covers state models, validation and acceptance evidence.
- [Explicit Contracts Engineering Gate](engineering/EXPLICIT_CONTRACTS_GATE.md) covers domain and interface changes.
- [Product feature catalog](product/FEATURES.md) records shipped user-visible
  behavior, safety boundaries, and implementation anchors. Version records live
  under `product/releases/`.
- [Name glossary](glossary/README.md) lists martial arts, skills, items, yokai, effects, places and titles in Chinese, English and Japanese, from the game's own text.
- `knowledge/versions/` holds reverse-engineering and acceptance records scoped
  to one game executable. Each version gets its own directory; an older
  version's records are never rewritten into a newer version's truth.
  - **Current PC 3.x (DLC2):**
    - [PC v3.00.01 (`3.0.1.0`)](knowledge/versions/pc-v3.00.01/README.md) — DLC2 baseline, offline parity, GPU ABI v3 search, and evidence limits.
      - [Scroll and equipment generation](knowledge/versions/pc-v3.00.01/scroll-and-equipment-generation.md) — RNG, seed-bit gates, Rarity 5 synthesis, and static pool rules.
      - [Scroll painting and rarity lifecycle](knowledge/versions/pc-v3.00.01/scroll-painting-and-rarity.md) — scroll drops, finishing touches, repainting, and scroll fusion.
      - [Ethereal weapons and gear rules](knowledge/versions/pc-v3.00.01/ethereal-weapons-and-gear-rules.md) — Ethereal affix rules, Enhanced Martial Arts, Hell weapons, and Yasakani Magatama.
      - [Set Bonus and Set Bonus+](knowledge/versions/pc-v3.00.01/set-bonus-and-set-bonus-plus.md) — fixed-set tiers, mixed-piece counting, and table data.
      - [DLC2 endgame tables and Graces](knowledge/versions/pc-v3.00.01/dlc2-endgame-tables-and-graces.md) — endgame Graces, progression caps, Penance, and restricted skills.
      - [Combat and damage mechanics](knowledge/versions/pc-v3.00.01/combat-damage-mechanics.md) — damage formula, Enhanced Martial Art & Hell weapon channels, and Ki damage.
      - [PC v2.02 to v3.00.01 / v3.00.02 combat diff](knowledge/versions/pc-v3.00.01/pc202-to-pc30001-combat-diff.md) — combat formula and data-table changes from PC 2.02 to DLC2.
    - [PC v3.00.02 (`3.0.2.0`)](knowledge/versions/pc-v3.00.02/README.md) — shifted runtime offsets, live-write matrix, postcheck forensics, and remaining acceptance boundaries.
      - [Double-Grace and equipment/scroll lifecycle audit](knowledge/versions/pc-v3.00.02/double-grace-and-lifecycle-audit.md) — PC `2.02` vs `3.0.2.0` Grace guard, Shura, Penance Stone escrow, confirmed scroll bugs, BFS/TLA+ state machines, and open boundaries.
    - [PC v3.01.01 (`3.1.1.0`)](knowledge/versions/pc-v3.01.01/README.md) — `0x0301_0001` save revision with unchanged inventory offsets, `Player` `+0x8`/`+0x10` shifts, Shura Jade `merchant_spent`, 3 changed `archive_03` tables, Double-Grace `0x11C25A0`, Crucible 5-affix fix, and `norm_eq=True` Shrine Preset/Soul Core/Scroll Engine invariance.
      - [Temporary custom scroll encounters](knowledge/versions/pc-v3.01.01/custom-encounters.md) covers the PC 3.1.1.0 mission roster, rank projection, terrain lock and offline evidence.
      - [Combat and equipment optimization](knowledge/versions/pc-v3.01.01/combat-research.md) covers scoring, stacking, action selection and [migration checks](knowledge/versions/pc-v3.01.01/optimizer-port.md). The [research tools](../research/pc30101_combat/README.md) include the offline comparison suite.
  - **Historical PC 2.x (pre-DLC2):**
    - [PC v2.00.02](knowledge/versions/pc-v2.00.02/README.md)
    - [PC v2.01 (`2.0.1.0`)](knowledge/versions/pc-v2.01/README.md)
    - [PC v2.02 (`2.0.2.0`)](knowledge/versions/pc-v2.02/README.md)

## Maintenance rules

- Keep conclusions version-, evidence-, and scope-qualified. Automated and
  synthetic checks are bounded evidence, not a claim of live-game or player
  acceptance.
- Run `./tools/run_python_tests.ps1 -ScriptPath tools/audit_documentation.py` after documentation link changes.
  The audit is offline and checks local Markdown targets.
