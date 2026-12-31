# Equipment optimizer models

Three finite models of the read-only optimizer. `tools/check_models.ps1` checks each one and its deliberate faults.

| Model | Covers | Implementation |
| --- | --- | --- |
| `CombatCompare` | One open comparison: read, search, cancel, edit, close and late replies. A shown result matches its request, carries complete proof, keeps the Yin cores fixed and never adds a Yang core that repeats a Yin core. | `CombatOptimizer.tsx`, `combat-model.ts`, `save_app/loadout/combat.rs` |
| `ReadScope` | Which saved items may be offered. | `save_app/loadout/read_scope.rs` |
| `EffectRead` | One unreadable effect line does not discard an item or an outfit. | `save_app/loadout/combat.rs` |

[Product contract](../../docs/product/combat-optimizer.md) · [Read contract](../../docs/product/optimizer-read.md)
