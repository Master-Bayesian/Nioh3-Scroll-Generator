# PC 3.01.01 | What the evaluator needs from a character

A complete equipment selection does not tell the evaluator how many points can be moved, which skill is enabled or which level to use for a summoned actor. Keep those inputs with the result. The fields below are a contract for a future reader. See also the [world and reward maps](world-progress.md), [bloodstone and title accounts](profile-investment.md) and [nine progression scalars](spirit-force-source.md). Only the existing selector and equipment operations were exercised in the editor.

[Research index](combat-research.md) · [Inventory replay](finite-loadouts.md) · [Evidence](combat-evidence.json)

## Three distinct roots

The table records offset, tag and **payload length**. All offsets and tags are hexadecimal. Counts and byte lengths are decimal. Each field has a four-byte key and four-byte length, followed by its payload. A counted payload starts with a little-endian 32-bit count. Arrays of nested fields have additional headers per row.

- **O** is the player object dereferenced through R14 in the selected blocks of `1137D30`.
- **E** is the equipment/progression object, reached through `[[R12]+10]` in `1129730`. Offsets are relative to that pointee.
- **S** is the progression context for `1135DA9`. The stage byte also feeds [menu limits](allocation-budgets.md). Never substitute the latest completed mission or a mode enum.

| Source | Tag | Bytes | Use |
| --- | --- | ---: | --- |
| O+94 | `607E11FF` | 32 | Seven current attributes |
| O+B0 | `614D187E` | 32 | Seven reset minima |
| O+CC | `AD211F91` | 12 | Two initial weapon keys |
| O+D4, +D8 | `7C53B0C6`, `360E2D48` | 4, 1 | Initial guardian and one-time allocation flag |
| O+100 | `3520992B` | 12 | Two equipped guardian IDs |
| O+108 | `618D6712` | 8,580 | 128 guardian rows of 67 bytes |
| O+148 | `2441B18A` | 2 | Guardian threshold |
| O+5E80, +5E84, +5E88, +5E8C | `29C05501`, `F454D443`, `D21F2944`, `5A3AADF8` | 4 each | [Extra allocations](extra-allocation.md) |
| O+5E90 | `CADD9D3B` | 4 | Extra points purchased |
| O+5F18 | `5B7B8239` | 8,604 | 200 title rows of 43 bytes |
| O+6010 | `083C1325` | 364 | Ten budget groups, each with a key, total and spent amount |
| O+6050 | `ADBC4181` | 8,404 | 300 pairs of skill flags indexed by a 16-bit key |
| O+6090 | `9BB231A2` | 128,004 | 2,000 skill rows of 64 bytes |
| O+6110 | `E6DE8251` | 544 | 27 skill assignments of 20 bytes, each `601F2285` contains four u16 lanes |
| O+6350, +6354 | `7E4E8121`, `E8E86AAE` | 4, 1 | Clan membership and cycle |
| O+63B0 | `32AF52F6` | 188 | Four selected effect rows of 46 bytes |
| O+6A60 | `5F81D21B` | 4 | Current level |
| E+23B62C | `F39D4F09` | 4 | Active style |
| E+23B630 | `6B52DB66` | 164 | Two full equipment pages, each `54B78304` holds 17 indices |
| E+23B6B8 | `AB0E9943` | 124 | Ten `36BFE4B6` selector rows. The combat plan uses eight |
| E+2461B4, +2461B8 | `6DF759E5`, `2EC1E76C` | 4, 4 | Two unarmed inputs |
| S+45 | `A6C2D359` | 1 | Stage |

## Why every nested field matters

The linked collections are converted to bounded temporary rows. A row in memory has different padding from a serialized row. The triples below give temporary offset, nested tag and width. The [evidence index](combat-evidence.json) contains exact layouts and outcomes under `profile_fields` and `profile_supplement`.

| Collection | Ordered nested fields |
| --- | --- |
| Guardians | `00 9EC71EC4 4`, `08 31F58C89 8`, `10 7E167570 4`, `14 B412C027 1`, `15 D8BD6F8C 1`, `16 99641529 1` |
| Titles | `00 36B39CC7 2`, `04 53310FC2 1`, `08 A4AF439B 4`, `0C 27D63D4F 4` |
| Skills | `00 E6A3A9B0 2`, `08 CC03F7B1 1`, `09 5E296F9C 1`, `0A C573E184 2`, `0C 5EA83962 2`, `10 0474B37D 8` |
| Clan effects | `00 BA6279E7 2`, `04 9FBCCAB5 4`, `08 15C9A99D 4`, `0C 512062D6 4` |

The guardian registry contains the ID, a separate eight-byte value, the level and three individual bytes. Resolve the actual ID and [registry level](guardian-attack-and-levels.md) before scoring. The title key and rank live at different offsets. The four clan fields are the effect group, value, clan ID and ordinal. Keep membership, cycle and selected effects separate. Do not synthesize all possible clan benefits from the membership alone.

`99F3C0` initializes the skill tail. `9A642C` copies up to 2,000 occupied list entries into 24-byte temporaries. An unused serialized row decodes to **[0, 0, 1, 1, 0, 0]**. A rank of one alone would create thousands of spurious skills. Require the correct nonzero key, rank and enable state. Skill assignments are separate from the learned list. See [passives and Mystic Arts](passive-skills-and-mystic-dyad.md).

## Paying for a skill and applying it

`113A229..113A2BA` serializes the first ten group rows selected by `AAFAF8`. The nested fields are `C95973D7` (group), `43720F86` (total) and `F45A73BD` (spent), all four bytes. `1E35B4` and `1E35F4` retrieve the last two values from the original keyed row. `113A30E..113A39A` separately emits `104AF70F` (two-byte key), `3EC2E54D` and `041445F4` (one byte each). `31BE60` and `82BE68` read the two bytes independently. Empty keys returned zero in the miss controls. Preserve the presence of each row when importing it.

`31B788` reads the budget group at +40 in archive 03 member 351. In all 1,190 keyed records the maximum rank at +A2 is one. `3F03B0` accumulates the per-rank cost in either direction. `3F049C` checks the maximum first. Of the current rules, 632 charge between one and three points for rank one. They belong to groups 1 and 4. A nonzero later price field cannot override the rank ceiling. A zero price alone does not grant a skill.

In the optional balance check at `3185E8`, signed remaining points must cover the signed cost. An exact balance passes with code 0. One point short returns 2. Direct and incremental writes to **existing** groups through `3F0318` and `3F02B8` clamp spending between zero and the total. The fixture tests the comparison after the previous conditions. It does not bypass or resolve those conditions for a proposed purchase.

For an owned-equipment search, keep learned skills and assignments fixed. Use their actual selectors and enable state even when remaining points are zero. A search allowing skill changes also needs the group balance, occupancy and prerequisites. Spending alone cannot reconstruct them.

## Reproduction and boundaries

- `snapshot_wire.py` checks 15 fields against synthetic source bytes and every guardian row after `A67DC8`. Counts are 0, 1, 3 and 128. Revisit a short list after a full list to detect retained data.
- `snapshot_more.py` exercises eight more tags and checks nested rows, including title lists of lengths 0, 3, 200 and 201. `snapshot_skills.py` checks 0, 2, 2,000 and 2,001 skills, then repeats the short case. The extra row is a conversion control. Reject inconsistent reader counts.
- `snapshot_selectors.py` checks the active style again and adds the two equipment groups. For 384 results of `owned-inventory.rs`, the 316 bytes emitted at `11298D1..1129CF9` match the editor's three complete fields by SHA-256. There are 192 distinct selections because the allocation changes independently. Changing style and swapping the last two core indices both change the digest.

- `snapshot_budget.py` compares both bounded writers with independent keyed lookups for empty, partial, full and overflowing lists, then repeats the partial case. `skill_budget.py` checks 8,330 signed rank deltas, six positive group/price pairs, no-cost controls, clamp behavior and the isolated comparison branch. See `skill_balance` in the [evidence](combat-evidence.json).

These 28 distinct field bindings cover selected writers. They do not verify the entire container, all possible reader paths or any real character. When a required field cannot be established, keep that dimension fixed if the input permits it. Otherwise report an incomplete evaluation. A missing registry, a missing selector and a genuine zero bonus must remain distinguishable.
