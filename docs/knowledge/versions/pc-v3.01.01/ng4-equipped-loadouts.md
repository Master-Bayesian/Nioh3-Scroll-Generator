# Eleven positions, one difficulty and a direct scroll · PC 3.01.01

**Both loadouts pass the editor's offline equipment check with a revealed scroll.** An ordinary `DD82` scroll can supply the sixth Susano marker directly at rarity 4. Neither an R3 promotion nor a successful extra painting roll is required in this example. Without the reveal flag the combat code still rewards the same marker, but the equipment validator refuses the record. A damage test alone would miss that distinction.

[Combat index](combat-research.md) · [Iai and Arts controls](atago-iai-and-followups.md) · [Set thresholds and the earlier projection](versatility-loadouts.md) · [Passive alternative](passive-skills-and-mystic-dyad.md) · [History](versatility-and-hit-order.md) · [Evidence](combat-evidence.json)

## Two constructions

| Slot codes | Common templates | Seeds, in order |
| --- | --- | --- |
| 0, 1, 13 | `4BF7` 备前传太刀, `4167` 美浓传太刀双刀, `CC31` 长弓 | 29718, 8813, 8813 |
| 9, 10 | `4987` 八尺琼勾玉, `2B98` 护身符 | 8813, 8813 |
| 15 | `DD82` 百境百怪绘卷·仁王 | 2965 |

| Option | Slots 4–8 from helmet to feet | Seeds in order | Source of Versatility |
| --- | --- | --- | --- |
| Eccentric | 绝群倾奇之铠, `EFED DEF2 9615 8454 9F56` | 52072 on each | Five plus pieces with the count reduction enable `6982` tier 6+ |
| Atago | 侍大将中铠, `C745 2110 8855 A511 46AA` | 15117, 15117, 20386, 20386, 20386 | Selected passive `8781`. The five armor pieces carry `EDDE` instead |

The two weapons, bow, two accessories and scroll carry `CE68`. The reduction is on the magatama. Different templates can share a seed. They have distinct inventory identities. All ten equipment requests use difficulty index 4, mode 1, level 200, +30, rarity field 5, ordinary reward with zero flags, and four progress inputs of 9999. Each witness belongs to the full 65,536-seed search per template discussed in [the earlier analysis](versatility-loadouts.md). Availability from any particular encounter, progress path or inventory remains untested.

The ordinary scroll is level 200 at playthrough 4. For revisions 1 and 2, seed 2965 produced the following ID and value pairs in both the initial and finalized lists. The completion preview also kept the same five effects, down to the metadata and tail words. A separate roll with zero starting counter and pity missed its painting threshold, drawing 9,523 against 2,999.

| Line | Effect | Raw value |
| ---: | --- | ---: |
| 1 | `DAC2` | 150 |
| 2 | `774F` | 131 |
| 3 | `97D9` | 68 |
| 4 | `3F41` | 11 |
| 5 | `CE68` | 0 |

The tested record uses revision 2. Its reveal flag, inventory keys, identities and other controlled fields are supplied by the fixture. The installed preview provides an effect sequence. It does not identify a source enemy, perform a mission clear, or prove the game issued the record. The equipment generator's normalized 240-byte output is observed before it returns. Each of the first 232 bytes is compared, then the fixture assigns its own inventory key and identity. This preserves the weapon and armor seeds at `+22`. The scroll is a controlled assembly using the displayed seed `+20`, level 200, four initial challenges, the reveal flag and all five 24-byte effect slots. No map provenance or mission completion is assumed.

## Three different acceptance questions

1. **Do the attributes meet the requirements?** The armor and accessories pass `316ABC` and `316A4C` with raw stats `[100,25,50,200,130,25,82]` in parameter order. The componentwise minima without renovation are `[6,0,0,0,0,12,0]` for Eccentric and `[7,0,0,7,0,12,0]` for Atago. A zero means none of these pieces imposed a threshold on that axis. Each nonzero bound was reduced by one in isolation. At least one of the seven pieces then failed. This gives 63 and 70 joint-bound checks in addition to the individual piece checks.
2. **Can the editor select all eleven records together?** The in-memory fixture sets and checks both revision fields (`+08` and `+15C`) as `03010001` and rereads all eleven seeds. The test uses `VerifiedEquipTables` from the installed 3,785 items, 1,191 skills and 78 commands. It calls `prepare_loadout_equip`, applies the frozen decision twice, checks both outputs for equality, verifies the resulting checksum and reads all positions back through `inspect`. The second style is empty. All eleven selected payloads match the combat inputs byte for byte in each profile. The same fixture rejects an unrevealed scroll, unpurified armor or scroll, exchanged melee/ranged, head/torso or accessory/weapon positions, a wrong bank and a repeated held record. Each failure is tested independently. The passive is a separate combat input. This gear-only workflow does not learn a skill.
3. **Does the bonus work?** Full `317030` builds and the same controlled mixed 26/14 contact used in [the previous comparison](versatility-loadouts.md) give these results. The events preceding each contact are controlled history inputs. Hand, source and other equipment are fixed within a row.

| Profile | Held input | Initial HP | After 1 event | After 9 | After 9 without scroll marker |
| --- | ---: | ---: | ---: | ---: | ---: |
| Eccentric, sword | 2705 | 1,026 | 1,282 | 1,748 | 1,457 |
| Eccentric, dual swords | 2739 | 1,122 | 1,404 | 1,913 | 1,594 |
| Atago, sword | 2705 | 1,159 | 1,450 | 1,976 | 1,647 |
| Atago, dual swords | 2739 | 1,262 | 1,579 | 2,152 | 1,793 |

The two armor sets also change other generated effects. These four rows cannot isolate Atago's Arts bonus. The direct comparison is the last two columns within a row. On Eccentric, losing one armor marker, one plus flag or the reduction also drops the damage stack source. On Atago, the selected passive survives those independent armor and reduction controls. Removing the reduction still loses Versatile Core.

**Reproduction.** `generation-proof.rs` → `wear.py` → `eleven-positions.rs`. See `generation-candidates.json`, `wear.json` and `equip-replay.json`. The latter two bind 2,552 bytes per profile by SHA-256. The observer runs on an isolated build copy. Its full generator report matched the ordinary run, including all candidate digests. The two synthetic plaintext fixtures are created only in memory. No game, player data, package startup, write transaction or installation is involved. The 26 combat projections and 260 contacts include deliberately ineligible controls.
