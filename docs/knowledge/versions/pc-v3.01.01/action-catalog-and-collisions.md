# From an action to possible hits · PC 3.01.01

[Combat reference](combat-research.md) · [Weapon and channel selection](martial-arts-and-hit-channels.md) · [Evidence](combat-evidence.json)

**Decision.** Never migrate an optimizer scene by matching its display name, action number, or even its 336-byte parameter digest alone. A single action can select different rows for two receiver types. A projectile can use another action as a row template without executing that action. The next input can depend on a changed transition record even if all direct hits still match.

## What changed since PC 2.02

The comparison is restricted to the same 17 weapon resources and nine common resources. PC 2.02 contributed 11,885 records. PC 3.01.01 contributes **12,210**. This interval includes intervening updates. The values below cannot date a change to a particular DLC or patch. It also does not follow that there are 12,210 playable techniques.

| Comparison within each matched resource | Count |
| --- | ---: |
| Unique action ID on both sides | 11,878 |
| Added / removed IDs | 332 / 7 |
| Actions with changed parameter blocks | 1,291 |
| Changed ordered direct-row lists | 80 |
| Direct list changed with identical parameter bytes | **34** |
| Changed number of direct rows | 52 |
| Same count, changed ordered physical/elemental/Ki inputs | 3 |
| Changed extension list / changed transition list | 17 / 10,720 |
| Identical parameter, ordered direct list, extension list and transition lists | 942 |

An action may differ in several respects. The transition breakdown counts distinct matched actions. Each differing list is classified by the first applicable test. No action in this comparison falls into two transition classes. First, 5,068 have a length change. Among the equal-length comparisons, 3,106 differ in the first six target words and 2,546 differ elsewhere while agreeing in those words. A length change can hide a target or guard change within that group. Content changes in record references, guards or ordering need not affect a natural input. The local equality test excludes global events, global damage, temporary object state, animation, task progress and runtime resource precedence.

### A stable parameter hides a changed attack

Hatchets (手斧), skill `0x0054` 鬼神陀螺 / Deadly Spiral, comparison resource `0x600000158`, action 25296. All five direct references remain. The only differing byte offset on aligned damage rows is `+0x10`. The whole parameter stayed equal. Current skill family 9 joins through weapon token `0x027C`. One matching current template is 平三手斧 (`0xC783`).

| Local row | PC 2.02 physical | PC 3.01.01 physical | Elemental on both | Ki on both | Current start |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 11 | 16 | 4 | 30 | 46 |
| 1 | 12 | 18 | 4 | 30 | 46 |
| 2 | 13 | 20 | 4 | 30 | absent |
| 3 | 14 | 22 | 4 | 30 | 106 |
| 4 | 100 | 100 | 50 | 50 | absent |

Start is the file's timing coordinate. Two rows share a start, two have no direct start, and a duration or repeated contact may change their contribution. Adding the five physical values and reporting a whole-move buff would be unsound.

## Reconstructing identity

1. Read the 570-entry archive 01 via its own directory and load index. A resource with a 16-section directory starts at byte 132. Check that all 16 spans are consecutive and end at the member boundary. All 427 such members pass the tested width checks. The remaining members include headerless tables.
2. For weapons, use archive 03 ordinal 559 (19 × 28). Seventeen rows have the high marker in `+0x18`. Retain the lower 31 bits as a historical comparison index under namespace 6. Join the family token at `+0` and the directory key at `+8`. Sixteen tokens match the melee families. Keep token `0x3C2E` separate. For common resources, use ordinal 717 (25 × 52), directory field `+0x18`. Match historical categories 0, 20, 1…7 to rows 4, 5, 9…15 respectively. The additional directory row 17 (key `0x6461`, member 332, 801 records) was deliberately kept outside the 26-resource comparison. File membership does not establish actor ownership.
3. In archive 08 member 0, each of 9,514 dictionary records at `8+8i` contains a key and an offset relative to that record's start. Join the resulting string with the leading slash to the exact LFMO name. Each of the 17 old weapon names still matches. Each of the nine common matches preserves every old action ID and has at least 39 byte-identical parameters. The common binding is a strong file match. Treat the old category labels as comparison labels until the actor's actual installation order is observed.
4. Sword resource `0x600000184` now follows `559[2] → 0x7069 → 01[446]` (previously 404). It has 736 actions versus 725. Global key `0x6832` resolves to `01[384]`, 630 rows × 208 bytes. Global damage key `0x5525` resolves to `01[277]`, **877 × 192**. Loader requests at `0x2290824` and `0x22909A0` and readers `0x3DBDE4`/`0x3F4940` distinguish the two banks. The current `0x92C3C8` cutoff is `0x36D`. Keys 820, 821 and 876 read a row. 877 and 65535 fail. The old maximum index 820 would discard 56 slots, although no scheduled default reference in this 26-resource subset used the new range.

### File layout and the runtime boundary

The member begins with a u32 count and sixteen little-endian offset/size pairs. In section 0, read the u16 action count at `+0x04`, followed by the length list at `+0x40`. Align the length array to 16 bytes and read each variable-size record as eight groups. Each group starts with a count and contains u16 indices. Honor its declared extent, preserving gaps and duplicates. The loader at `0x70E7F8` materializes runtime pointer arrays. The study reconstructs those inputs to the readers. It does not execute the entire allocator and installation path.

| Group / section | Meaning | Evidence |
| --- | --- | --- |
| Section 1, 336 bytes | Parameter `+0x0C` ID, `+0x16` signed base cost field, `+0xDC` linked skill or `0xFFFFFFFF` | 2,798 records link to current skill rows. 688 distinct nonempty keys versus 602 before, 87 added and one absent in this file set |
| Group 0 → section 2, 192 bytes | Ordered damage records | 12,505 references. 8,055 actions have none, 2,804 have multiple |
| Groups 1…6 → sections 3, 9…13, 128 bytes | Ordered transition references with six leading target words | 738,267 occurrences, with repetition. Input and state conditions remain necessary |
| Section 5, 208 bytes | Local event definitions | Separate from the global event table |
| Section 7, 336 bytes | Spawn definition, action `+0x12`, signed selector byte `+0x15`, default key `+0x128` | A selected damage row supplies a contact template. No recursive action execution |
| Group 7 → section 15, 16 bytes | Additional event records | 2,062 additional timed event slots |

The 16 base entries run at parameter `+0x40+6i`. Each carries command, tick and argument. Negative signed command words are inactive. `0x3DC598` and `0x3DD980` also read the file-declared extension slots through the action's `+0xB0` pointer span. `0x3DBDE4` resolves the observed 44,811 active definitions. There are 18,169 local, 23,911 global (subtract 10,000) and 2,731 spawn commands (subtract 20,000 for the local spawn record, with shared global event 0). The additional 83 active row triggers start at damage `+0x60+4i` for four slots. The command lookup was verified. The second word was recorded, with timing semantics unresolved. Do not add another scheduled event for it.

### Priority and projectiles

The priority resolver `0x3F4CE0` uses `0x70E6D4` for the number of sources, `0x70E5F0` for order, and `0x1099880` for active action identity. Eight controlled combinations cover flag `0x76`, both styles and either held slot. In the 23-source branch the first category is `15 + style + 2 × alternate`, with categories 4 and 5 swapped for style 1. In the 26-source branch the leading categories are 13, 14 and 12. Deactivating the first matching record changes the chosen owner. A missing ID returns null. Bind the selected owner before consulting a row selector.

`0x3F3A54 → 0x3F3A70` selects an explicit action when the ID differs from 65535 and the signed selector is nonnegative. It checks the owner against `+0x7E8` and the selector against the row count. Failed lookups, wrong owner and out-of-range selector all reject an **explicit** request even with a valid global default 821 in the fixture. Without an explicit request the global selector may supply a default.

| Result of a scheduled spawn in the controlled single-file view | Count |
| --- | ---: |
| Explicit row in the same file | 1,001 |
| Global default row | 1,466 |
| No default row | 259 |
| Explicit selector outside the local list | 5 |

All five exceptions are resource `0x60000010F` actions 1787, 25334, 25336, 25338 and 25340, slot 14, command 20012. They request target 25608, selector 1. The old list had two rows, the current list has one. Cross-resource installation, runtime rewriting and the actual branch used by a live actor still need to be checked. No defect or lost hit is inferred from the local rejection. Even a spawn with no primary row can have other behavior.

## Reading candidate contacts

At MAIN `0x69AECC..0x69AF1F`, packet `+0x190` points to the 192-byte row. Its signed `+0x10` and `+0x12` words are multiplied by the float32 representation of 0.01. `0x69B6B2..0x69B6E8` reads unsigned `+0x1E` and uses signed `+0x5A` instead if packet `+0x287` is set and the override is nonnegative. All direct references and all 877 global rows were tested against both Ki cases. 115 direct references have a nonnegative override and 878 have zero physical and elemental values with positive base Ki.

- **居合 (Iai Quickdraw)**, Sword skill `0x91B3`. IDs 25243, 25246, 25247, 25283, 25248, 25335 and 25336 have 0, 0, 1, 2, 2, 0 and 2 direct rows. At 25247 the first triple (physical, elemental, Ki) is `0/0/50`. Compare `50/24/100`, `170/100/100` and `190/130/150` on the first rows of 25283, 25248 and 25336. An observed skill key alone cannot select one.
- **燕返（水） (Swallow's Wing, Water)**, Sword 25358. Direct `8/13/50` at tick 15. At the same tick commands 20003 and 20004 request action 25517, selectors 2 and 1. Their triples are `0/0/100` and `0/30/100`. Keep setup hits separate. The three templates do not assert three contacts.
- **水形剑 (Water Sword)**, Dual Swords 25330. Rows 0 and 2 start at 7 with `9/8/40`. Rows 1 and 3 start at 12 with `9/8/10`. The two pairs split by receiver as shown below.
- **群狼　贰 (Wild Surge II)**, Hatchets 25299. Of ten rows, 1, 3, 5 and 7 use `52/10/80` at ticks 19, 27, 35 and 43. Rows 2, 4, 6 and 8 carry `26/10/80` with absent start words. Other triggers remain possible.
- **飞圆 (Flying Shield)**, resource `0x6000000FD`, IDs 25203 and 25204. Neither has a direct row. At tick 24 commands 20008 and 20009 select different rows of 25244, giving `90/48/100` versus `168/67/150`. Across the whole file set, 692 actions with zero direct rows have at least one scheduled spawn.

The direct start field `+8` uses 65535 as absent. The file also carries `+0x0A`, `+0x0C`, `+0x0E` and `+0x0F`. The temporal interpretation of the latter fields comes from the older reader until the corresponding current lifecycle has been verified. A file tick alone does not establish the video frame or how often a row lands.

## Receiver and history controls

In the local predicate `0x12207F5..0x1220835`, damage flags at `+0x48` reject a receiver whose `[receiver+0xE8]+0x80` equals 0 if bit 7 is set, or equals 1 if bit 8 is set. The local rejection path is `0x122240E`. Values 2 and a missing type pointer pass these two tests. Other checks still follow. Of 12,505 direct references, 300 have only bit 7, 287 only bit 8, six both and 11,912 neither. The two checks admit 12,199 for type 0 and 12,212 for type 1. Type labels are deliberately numeric.

In Water Sword, `0x102` admits type 0 and rejects 1. `0x82` does the reverse. For those two types only one row per tick survives this test. **165** action/start windows contain both directional filters. This is a useful counterexample to automatic row summation.

`0x4E97A0` returns group 200 when packet bit 15 is set, otherwise 201 if bit 23 is set. Otherwise `0x4E9A38` uses byte `+0xA5`, falling back to bits 17 and 18 as a two-bit integer on 255. All sampled direct references carry explicit bytes. The fallback is a synthetic control. `0x4E966C` checks group together with source identity. Row bit 58 admits a second owner-resolution path via `0x930490` and `0x4E9700`. There were 64 such direct references. A sibling source with the same owner, a distinct owner, different groups and an empty list were compared in 864 synthetic scenarios. This checks membership of an existing history list. It does not construct the real time-dependent list, prove contact geometry or settle action cancellation.

## Reproduction

The [pre-pool replay](attack-defense-and-motion.md) also tests both signs at row `+0x56`, including references where the two signed overrides disagree. The [ownership checks](direction-and-attack-ownership.md) produce the paired flag from separate actors.

The local package contains `motion_source.py`, `motion_index.py`, `motion_native.py`, `motion_delta.py` and `collision.py`. The compact action data preserve resource key, file index, hit indices, extension order and spawn resolution. The separate reference file preserves repeated transition occurrences. The native projectile replay stops before registering the accepted row, with explicit stack depths for the two call sites. When changing the action library, keep a counterexample for wrong resource ownership, an inactive higher-priority ID, a missing action, a bad selector and a valid default. For the next step compare the selected contact with a version-bound in-game capture before attributing a full-move change.
