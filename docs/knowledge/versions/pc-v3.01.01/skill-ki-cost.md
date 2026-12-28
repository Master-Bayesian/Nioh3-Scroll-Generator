# Why does the same skill cost different amounts of Ki?

PC 3.01.01, build 27649325 · [Reference](combat-research.md) · [Evidence](combat-evidence.json) · [Water Sword](water-sword.md) · [Arts Proficiency](arts-proficiency.md)

## A label can point in the wrong direction

A controlled high-stance opening has raw cost 200. With the player descriptor and agility score 20, the ordinary latch is 190. Feed one raw group at a time to the current stat writer `0x6fdb28` and execute the current latch. The table describes writer and consumer behavior. A group may lack an equipable source on the tested weapon.

| Group | Raw input | Bank offset | Resulting field | Latched cost |
| --- | ---: | --- | ---: | ---: |
| `30A6` | 125 | `1AC` | 0.125 | 166.25 |
| `BE59` | 125 | `1B0` | 0.125 | 166.25 |
| `0BF9` | 125 | `1BC` | 0.125 | 166.25 |
| `4298` | 125 | `5BC` | 0.125 | 166.25 |
| `5592` | 125 | `864` | 0.125 | 213.75 |
| `0FB2` | 36 | `844` | 0.036 | 183.16 |
| `83AB` | 36 | `84C` | 0.036 | 190 |
| `E947` | 100 | `38` | 0.1 | 170.9999847 |
| `2EB6` | 0 | `2F8` | 0 | 180.5 |

For `6DBA` at 125 the conditional field `+2F4` reduces cost only with a negative status in the tested list. With no status or only the positive control `31` the latch stays 190. With negative source `172` alone or both in either insertion order, it falls to 166.25. Replaying both signs guards against a misleading legacy variable name. At `+2F8`, signed −1 disables a curve but 0 selects a real grade. With grade 0 and 1,237 maximum Ki, costs at 1,237, 311 and 0 current Ki are 180.5, 125.40 and 114. Admission is a separate test. A zero-Ki latch can still be measured when the paid entry would be declined.

## Portable model for this branch

Read category from the current table. Its 111 entries pass native key lookup. A negative control at 255 returns no row. The current reference descriptor `#1155[0]` has prototype 100 and flags `0x8002003f`. Changing bit 31 reverses the agility result for both this descriptor and a second test descriptor. This is a fixture for the specified player. Check the actor descriptor for any different role.

Use signed action cost at parameter offset `+16` in hex. For this ordinary high-stance Water Sword path, preserve this order and round each operation to float32. Here B denotes an offset in the aggregated bank. All offsets below are hexadecimal.

1. Start with `1 − (B1AC + B1B0)`. Multiply by `1 − B844` when positive B844 is present, then `1 − B1BC` and `1 + B864`.
2. If byte `D7` is set, apply `1 − curve(0F36, actor+3258)`. Multiply by `1 − B5BC`. For this move, also multiply by `1 − B38`. At `6B8D69–6B8DB9` the skill must resolve, pass `AC383C`, have a zero word at `+24` and fail `3F3184` for index 15. The [two-loadout replay](water-sword-loadouts.md) checks the effect by removing and adding only this contribution. Byte `71C` enables a further reduction using option `FEB9` at 20 percent.
3. Add eligible positive `B2F4` to the curve term for a nonnegative grade at `2F8`. Curve `B3A8` uses the truncated missing-Ki percentage and the grade, divided by 100 for this term. Multiply by one minus the sum and floor the result at the current option `FD4A` of 0.10.
4. Where the descriptor permits, apply the skill agility multiplier. Multiply by the combined actor terms at `2E94`, `2E98` and `2EA0`. Floor at zero, then multiply by raw cost. Dodge has different constants. The independent model is restricted to this path.

| Supplied score | Ordinary multiplier |
| --- | ---: |
| 0 | 2.25 |
| 1–24 | 0.95 |
| 25–74 | 0.72 |
| 75 and up | 0.68 |
| 85 and up with the additional unlock | 0.59 |

The 495 contexts cover five source profiles, eleven agility and unlock settings and nine curve and current-state settings. Four phase costs per context match the original `0x6b838d` and `0x6b860d` slices bit for bit, 1,980 comparisons. `ki-cost.json` records the full grid. This does not establish how every inventory populates each field.

## A latch is not a receipt

The activation block `0x3da7f8` checks whether the trigger lies in the half-open update window. The dispatch at `0x3da9cb` programs debt. Ordinary finite payment, continuous payment and zero reset are distinct. The independent tick model matches 384 schedules over six updates each. The two controls that start a drain of 30 over three units and then schedule a payment of 12 over three units end the first new tick at 96 or 86, depending on whether the preceding drain already ran once. Keep old-rate ticks on the correct side of the boundary.

The debit slices start at `0x1896ef` and include `0x189c62` for finite debt. Finite payments have a lower cap of −1,000 in this fixture. The continuous path shown here ends before passive recovery and any later clamp. Scheduling a zero reset clears prior debt. A skipped scheduling call cannot be assumed to have reset it. Tests cover fractional steps, pauses and replacements. `ki-debit.json` contains the schedules and control states. A paused or free interval cannot generate a finite exhaustion score without a separate termination rule.
