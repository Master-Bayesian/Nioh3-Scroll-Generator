# When world progress changes the winning loadout

PC 3.01.01 · [Combat reference](combat-research.md) · [Character fields](snapshot-fields.md) · [Medicine](medicine-and-region-progress.md) · [Inventory test](finite-loadouts.md) · [Evidence](combat-evidence.json)

The old reference mode **50** enables none of the 36 current regional lines. The synthetic owner with raw mode 75 resolves to 150. On the paid dual-sword route, holding the inventory, attributes, event sequence and world condition fixed, that correction takes 42,579 to **43,899**. Without the active-world condition the two modes tie. An effect present in the stat bank still needs a qualifying attack.

## Four controlled projections

These rows use armor mask 31, Yang pair 1 and allocation 1 from the finite inventory test. The held weapon retains 3,295. The second component is a separate attack term. The test uses fully populated synthetic reward maps. It does not certify any particular character's purchases.

| Supplied world sources | Extra attack | Defense | Effective attack | Hits | Inactive | Active |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Neither | 0 | 4,694 | 3,295 | 52 | 40,973 | 40,973 |
| Completed area probes | 109 | 4,803 | 3,404 | 52 | 42,579 | 42,579 |
| Same plus both rank maps, region 50 | 109 | 4,803 | 3,404 | 52 | 42,579 | 42,579 |
| Same with region 75 | 109 | 4,803 | 3,404 | 52 | 42,579 | 43,899 |

In the last row, group `7D73` (近距离攻击伤害（地狱）) contributes 40, approximately 0.04 at bank `+818`. In this branch `69DDB1` requires packet `+288` and a true `1F38DC` before testing the field. The latter reads a nonzero u16 from the active global at `48F3848`. The explicit switch in this test is independent of the region code and weapon properties. Keep the alternative input `+4A0` clear for this check. A positive value there reaches `69DDF3` by a separate edge.

## Which fields to retain

Offsets and tags below are hexadecimal. Row counts, lengths and game values are decimal. O and S are the [player and profile objects](snapshot-fields.md). For the counted world maps, W is the separate object reached at `[[R13+8]+10]` in the selected writer. A row is a sequence of framed fields. Keep both the key and values even when one value appears redundant.

| Source and tag | Number of rows | Encoded bytes per row | Nested fields in order |
| --- | ---: | ---: | --- |
| O+5DA0 · `72C21DAB` | 10 | 36 | `78FCDEB9`, `81118CBF`, `8A2F4CB7`. Three u32 values |
| O+5DF0 · `8D0FAF11` | 120 | 36 | `C7119443`, `A64C0D7D`, `32FA6E85`. Three u32 values |
| W+388 · `783EBE3F` | 8 | 69 | `30570C71` u8, `95F9FC76` six u32, `D2075B93` six u16. Both arrays include counts |
| W+3C8 · `42FF28A9` | 64 | 46 | `4939E9B7`, `AC7534D2`, `76C4A15C` as u32 and `3E67BFD5` as u16 |

Each outer payload adds four bytes for count. The two W structures convert to temporary rows of 40 and 16 bytes. Their historical in-memory positions were 0x40 lower. The current writers begin at `112E7AD` and `112E8B7`. On both O maps, the original row contains a key, rank and separate amount. `A73D80` and `A3C27C` read node `+14` for the ordinary stat collection. The medicine-strength lookup through `24017C8` reads the amount at `+18` on the first map, then computes an affordable capped step. Changing the recorded amount without changing rank leaves the ordinary rank contribution alone. The reverse control varies the rank while holding spending fixed. Preserve incomplete and contradictory inputs for diagnosis.

The four one-byte fields from S are `+10/5990F4BA`, `+11/A0368A08`, `+44/382D9CE4` and `+45/A6C2D359`. In these experiments the profile behind the current world pointer is explicitly shared with the writer. Separate runtime conditions remain explicit inputs.

### First two maps

The original block `319048..319181` reads archive 03 member 70 (7 × 112) and member 1121 (36 × 120). The first pass can be suppressed by the session object's `+3026`. A nonzero rank is required. In `580BC0`, a clear low bit of row `+10` requires S+44 to be at least 1. Bits 1 and 2 require world conditions 8 and 9 respectively. These checks are cumulative. `58132C` uses the pointer at `4EC2980` and returns false if absent or if `A3074` masks it. The reference flags `D0F` enable 8 and omit 9. They are a scenario input. No save tag for these runtime flags is asserted.

For the second pass, `58B184 → 589798` uses S+11 to select member 408 (59 × 208). A nonzero override byte at `+CB` replaces the raw key at `+CA`. In all 256 byte controls only 75 → 150 and 142 → 177 remapped. The nine matching effective codes are 53, 57, 89, 150, 177, 216, 223, 224 and 234. Each admits four regional rows. These codes differ from the three-track ceiling index in the medicine query. The regional row's `+14` selects the mode, `+18` supplies the group and `+28 + 8 × rank` the value.

### Completion maps

`3194E6..3196DD` has three passes over a shared collector. The parameter inputs are archive 03 members 720 (42 × 216) and 1139 (5 × 56).

1. Match the first table's u16 at `+88` to the W+3C8 key. `589D58` reads the **first** value. `589C48` compares unsigned counts with four thresholds at `+34,+38,+3C,+40`, starting with the highest. Equality passes. For each attained tier j from 1 through 4 submit the nonzero group and value at `+92+8j` and `+94+8j`. Missing keys give zero in these trials.
2. For each category byte `+10` of the small table, `58A1BC` takes the **minimum** tier over the large rows having that category at `+8A`. Submit all earned category pairs at `+12+6i` and `+14+6i`, starting with i = 0. A missing low contributor can lower the entire category.
3. For m = 2 through S+45, `5DD30 → 71D3BC` selects lane m of the six u32 values from W+388. The key is the category byte. `71D1F0` compares against `+04+4(m−2)` for m = 2, 3 and 4. The matching group and value are at `+2A+4(m−2)` and `+2C+4(m−2)`. The loop really visits 5. `1DCF4E8` and `1DCF510` return zero there. No nonzero submission follows. Never fabricate a fourth pair after the end of a row.

At the complete synthetic thresholds, 168 individual submissions, 20 category submissions and 15 stage submissions yield `6A7C` Attack 109, `4BB6` Defense 109 and `3B0E` Luck 284 after merging. The final 15 submissions contribute 150 of the Luck. The preceding rank map can contribute to that same group.

## Verification

- `snapshot_region.py`, `snapshot_area.py` and `snapshot_world.py` check four bounded conversions, one over-capacity case and a short repeat per map, 420 amount-to-reward observations and 256 selector projections.
- `region_source.py` compares 120 condition combinations and 240 independent rank and amount trials. Ranks above the regional purchase range are lookup controls only.
- `area_source.py` checks 504 exact threshold neighborhoods, 50 complete passes, omission of each of 42 keys and 60 lane perturbations. It records every actual call to `317F58` and verifies the order and merged result separately.
- `world_replay.py` reuses the checked additive groups in the character rebuild. It binds the original editor inventory digests and replays 32 routes, 1,504 accepted hits. These tests do not load a live session, establish the world's current phase from a character alone or verify any UI preset.
