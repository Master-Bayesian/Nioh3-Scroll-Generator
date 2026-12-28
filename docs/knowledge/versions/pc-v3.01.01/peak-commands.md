# Which temporary bonuses can share a hit?

PC 3.01.01 · [Combat reference](combat-research.md) · [Triggered equipment](triggered-gear.md) · [Charge availability](prepared-rebuild.md) · [Evidence](combat-evidence.json)

**Two pairs of competing items use different rules.** The weaker of `CC42` and `10DE` is suppressed in both orders. Reversing `D247` and `3619` reverses which effect survives. A single strongest-per-icon rule fails.

**Command isolation.** The D138 rows force a successful command at zero familiarity. The ordinary use check refuses that weapon. For candidate qualification and a successful cast at raw 30,000, see [the actual gate and post-use event](spell-activation.md). Treat this table as a comparison of effects only.

The columns below use different fixed owners and attacks. Each column holds its own equipment, target and condition set constant. Both have 558 Onmyo power and start at 3,716 life. The fixture enters the successful item command or direct status path and advances one status frame. It does not enable a spell-set bonus here.

| Application order | Samurai total | Ninja total | Explanation |
| --- | ---: | ---: | --- |
| None | 550 | 489 | Ninja starts at 385 physical and 104 elemental |
| `CC42` | 633 | 563 | Physical and elemental factor 1.15 |
| `10DE` | 832 | 740 | Factor 1.5116, plus a separate incoming damage penalty |
| Both orders above | 832 | 740 | Two `312` entries, one suppressed |
| `D138` | 743 | 661 | Factor 1.35 on the forced success path |
| `10DE` and `D138` in either order | 1,123 | 999 | They multiply inside one status accumulator |
| `D247` then `3619` | 826 | 681 | The pill replaces the spell |
| `3619` then `D247` | 1,133 | 896 | The spell replaces the pill |
| `D247` and `47C2` in either order | 1,699 | 1,293 | `2BF` and `1D2` multiply on the physical channel |
| `10DE`, `D138`, `47C2`, `D247` | 2,273 | 1,803 | The two accumulated bonuses enter separate additions |

`47C2` is the consumable. An inventory entry, a selected summon core and a successful summon action represent different states. The table establishes the consumable's effect only.

## Calculation order

- Let `H` be the owner status object. In the final row, `H+80` holds 2.0406601428985596 and `H+88` holds 3.0870001316070557. Those values are produced by the original status update. Keep the extra precision until the game truncates the channels.
- The contact code merges each factor `x` through an additive value `A` and multiplier `M`. When `x >= 1`, add `x-1` to `A`. Otherwise multiply `M` by `x`. Apply the product of `A` and `M` to the channel. Preserve single-precision rounding at each instruction. `H+88` affects only the physical channel here. `H+80` enters both. The neutral physical multiplier for the last row is approximately 4.12766. Truncating the baseline first can lose a point even for a single factor.
- `peak_commands.py` compares the original accumulators and channel values at `69CB58`, `69CB77`, `69CBD8`, `69CC4F`, `69D05F` and `69D094` in 48 scenarios. Each of two powers is varied over eight inputs. The `10DE` factor is approximately `1.4 + 0.0002 J` and `D247` is `1.5 + 0.001 J`. Recompute both as powers change. The script gives exact single-precision instruction order.
- Capped-life scenarios follow `231D564` through the original `6F9088` write to 1,114 HP. The fixture resumes status evaluation on the same equipment after the store. An unrelated refresh of all player systems is outside this result. See [critical life](critical-life.md) for the threshold decision.

This table is a composability test. Before enabling a peak candidate, independently establish inventory, preparation, actor eligibility, trigger history, remaining time and target state. A simultaneous snapshot cannot establish that every cast fits a real combat window.
