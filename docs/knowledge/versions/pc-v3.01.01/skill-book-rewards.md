# Where does the Versatility book come from? · PC 3.01.01

**The first place to check is 海市蜃楼之城塞 (Mirage Fortress), object 81224.** The placement has label `CH02_MAIN03_FUTAMATA_ITEM_30`, type 7, and reward group 2049. In a separate reward replay, slot zero made `959D × 1`. The [skill collector](passive-skills-and-mystic-dyad.md) associates this item with 多才多艺 (`8781`). These are configuration and construction results. The actual pickup, prerequisites, learn operation and skill-capacity cost remain open.

[Research index](combat-research.md) · [Equipment alternative](versatility-loadouts.md) · [Evidence](combat-evidence.json)

## Follow the reference

All indices are zero-based. All offsets prefixed with `+` are hexadecimal. Mission and object keys in the table are decimal.

| Stage | Current reference |
| --- | --- |
| Mission | Archive 03 member 478, row 36, stride 408. Message `01C21231` at `+70` matches Archive 17 bundles 131 and 483. The placement key at `+58` is 61300. |
| File | Lookup in archive 08 followed by exact LFMO name matching selects archive 03 member 1006, with 33 records. |
| Object | Row 29, stride 320. ID 81224, type 7, group 2049, region 12811. Internal XYZ ≈ (288674.438, 22960.104, 106861.289). The coordinate system is not a minimap projection. |
| Reference | The ASCII label follows the record array. Use the offset at `+13C` relative to that string area. The key at `+72` is 50808, which is shared by other objects. |
| Reward | Member 404, row 898, group at `+04`. Slot 0 starts at `+08`. Its six words are `0,1,0,0,80,38301`. The last word is `959D` in hex. |
| Item and skill | The key at `282+152` matches `351+20`. Rule `351+18` is `8781` and its separate `+04` key is `9E78`. The name message `034DADAC` is shared by the item and skill level record. |

A useful live check would record the mission, progress, object state before opening, actual pickup text, item changes and the skill menu afterward. Retain a negative check on a character who has already taken the item. Coordinates alone cannot establish the correct interaction.

## Scope of the index

`skill-books.json` joins **350 skill rules to 345 distinct items**. It retains shared references and unused labels. Among these items 312 occur as direct, positive-count rewards. Of those, 179 have at least one attached reference in the three traced families. They split into 138 with a map reference, 36 with an enemy reference, and 5 with a first-clear reference. A link in this index does not establish that the content is enabled. The unresolved remainder includes both unattached groups and items with no matching direct slot.

- For placements, the 81 named resources contain 4,673 distinct object IDs. Each resource matches a mission placement key via the name directory. The first 320-byte record starts at offset 8. The first fields are ID, type, reward group and region. XYZ starts at `+14`. Preserve the mask at `+50` and other flags without guessing their full semantics.
- For missions, the four paired fields at `+9C/+A0`, `+A4/+A8`, `+AC/+B0` and `+B4/+B8` point to members 404 and 936 respectively. The first-clear and repeat interpretation follows the [previous lifecycle study](../pc-v2.02/equipment-record-lifecycle.md). Table membership and slot values were rechecked on this version. No direct volume linked via these four repeat fields. Additional fields are kept distinct.
- For enemies, member 1489 has 72 rows of 24 bytes. ID `+08` and group `+0C` match the named DLC2 controls. No first-kill or repeat condition follows from this pair.
- The protected crate's `skill_capacity_catalog_v302.json` provides independent test vectors for six different capacity items. All 66 named placements matched IDs, type, labels, group, region, secondary key and positions. All 79 selected mission slots across 37 missions and three enemy controls matched. The overall cross-check covered 158 item entries. Three excluded object IDs also have records (158506, 4015681 and 8040976). They remain excluded because a table entry can survive even where players report no pickup.

## What the game code did

Member 404 contains 1,672 groups and 936 contains 674. Each 104-byte group contains eight 12-byte slots. The two native selectors `0x59E270` and `0x59E3E4` use the reward context's local entries for indices below 8. Indices 8 through 15 walk the table keys at context `+08` or `+0C` through manager `+6C0` or `+6C8`. The probe uses this second path. It does not treat either context key as a slot pointer.

| Table | Slots checked | Type 0, nonzero item | Type 1, fixed key | Type 2, other group |
| --- | ---: | ---: | ---: | ---: |
| 404 | 13,376 | 1,709 | 630 | 2,093 |
| 936 | 5,392 | 1,156 | 0 | 743 |

For the 6,331 nonzero keys, execution enters the dispatch at `0x596EC4` through either `0x596E90` or `0x1DCABC4`. The type selects one of `0x5972C0`, `0x2509A90` or `0xA50950`. Only type 0 passes the key directly to the ordinary item path. Its count argument defaults to one if the recorded count is zero. The index keeps positive counts only. Parameter 80 resolves in member 1457 to the five integers `0,2000,6000,1370,630`. They are not the probability of finding this book.

A second pass ran the entire ordinary item return path for **340 entries, 312 IDs and six controlled mode bytes**, 2,040 constructions. It compared IDs, count, record serial and record digest with the counter reset per mode. The handler copies the requested non-equipment item via `0x3469EC` and `0x548E60`. All 340 records matched across modes 0–5. At `0xB0804C`, modes 2–5 consult four initialized replacement lists at `0x47EF140`. These 96 bytes came from the version-pinned executable's data section. All 24 positive replacement controls passed, including 灵石 → 辉灵石 in mode 2. None of the six keys per list was a linked volume. This is a bound on this substitution only.

`reward-dispatch.json` contains slot and branch counts. `volume-records.json` records the full set of digests and controls. Their native receipts bind the code ranges. None of the probes modifies an inventory or simulates interacting with a map object.
