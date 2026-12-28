# When a weapon projectile inherits an element

PC 3.01.01 · [Combat reference](combat-research.md) · [Fixed and held scenes](optimizer-scene-index.md) · [Scripted spells](projectile-programs.md) · [Evidence](combat-evidence.json)

**A coating changes the preferred choice even between two charge levels.** With one fixed shield spear, target and hand attack of 2,520, the early throw prefers a controlled lightning hand at 61 over a water amulet at 30 by 31 HP. The charged throw prefers the amulet by 131 HP. The controlled hand is a field perturbation. The amulet passes through the ordinary item command. These are separate contacts.

| Local hit | Rebuilt hand | Lightning 61 control | Same control with water amulet | Water amulet on original hand |
| --- | ---: | ---: | ---: | ---: |
| Early circle, row 207 | 953 + 0 | 953 + 357 | 953 + 326 | 953 + 326 |
| Charged circle, row 208 | 1,826 + 0 | 1,826 + 513 | 1,826 + 644 | 1,826 + 644 |
| Flying kick, row 207 | 953 + 0 | 953 + 357 | 953 + 326 | 953 + 326 |
| Katana water, row 512 | 0 + 0 | 0 + 0 | 0 + 0 | 0 + 0 |
| Katana water, row 511 | 0 + 638 | 0 + 638 | 0 + 638 | 0 + 638 |

The cells are physical plus elemental HP, with channels truncated separately. Both water projectile rows inflict about 122.99 Ki in this fixture. Discarding zero-HP templates would remove an entire Ki hit. The sword has a different attack input of 2,613. Neither table row includes its initiating slash.

## Follow the action, owner and receiver

| Local resource | Action and tick | Command | Target action and selector | Hit row | Historical templates |
| --- | --- | --- | --- | ---: | ---: |
| 0FD | 25203 at 24 | 20008 | 25244 / 0 | 207 | 5 |
| 0FD | 25204 at 24 | 20009 | 25244 / 1 | 208 | 5 |
| 0FD | 25166 at 19 | 20015 | 25244 / 0 | 207 | 2 |
| 184 | 25358 at 15, slot 2 | 20003 | 25517 / 2 | 512 | 2 |
| 184 | 25358 at 15, slot 4 | 20004 | 25517 / 1 | 511 | 2 |

These are **five candidate launch paths to four distinct hits**. The ticks are action event positions. The association to historical named scenes uses their row and early/full/kick labels. The old template alone cannot distinguish the two uses of row 207. Other charge actions and the relative order in which the projectiles reach a target need their own checks.

All five spawn records have prototype key `BF2B1` (table 758, row 1456). `3C6956` and `3C6C05` initialize two different scales on the shot. The owner-reference block at `13B4979` binds `shot+260`. `70D688→92B950` populates the selectors and flags before ancillary services run. `3F3A54→3F3B1C` resolves the actual local hit pointer in the active library. Check the selected row before the attack writer. A primary attack or a global spell row is insufficient.

The native input constructor `4AC6A8`, writer `4EEAC8`, contact constructor `92CE64` and receiver `9312A8` execute on separate input and contact objects. At the receiver, `+190` holds the selected row, `+198` the type-4 projectile and `+1C8` the type-0 target. `930490` resolves the bound player through the shot. `69CE32` uses `shot+5A0` for both channels. Supplying a zeroed shot collapses the first throw to one HP. Setting only `+5A4` to 1.5 has no effect here, since the separate `+298` gate stays clear. The recorded owners, sender and target release their references after each trial.

## Two independent element gates

- For these shield-spear spawns, `shot+608/+60C` becomes `1/100h`. In the uncoated branch, event `1F` tests action word `+18h` bit 30 via `25FBB4→32FA35`. Inverting only that bit drops the early lightning channel from 357 to zero. A temporary water element still supplies 326 with this bit off.
- The two sword spawns have `-1/400000h`. That mask does not contain `40000h`. They keep the writer's `-1/100` inputs in the ordinary trials, including temporary fire and water. Turning on both the event and the separate spawn bit in a diagnostic trial allows the lightning hand to enter. Row 511 then deals 381 elemental HP.

`scene-shots.json` holds 70 trials and the 16 template links. The lab controls transforms, position, the active action and the existence of one accepted contact. It bridges the selected row to the writer. It does not simulate flight, spawn success, a moving target, collision arbitration, a critical hit, or the named peak/trigger conditions. Preserve those conditions when building the scene program.
