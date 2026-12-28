# PC 3.01.01 | The guardian's attack is a separate quantity

Use both equipped levels for [guardian contributions](guardian-spirit-contributions.md). Use the matched registry level for the summoned actor's attack. A cached melee score cannot substitute for that quantity.

## Ordinary local call chain

1. The full stat build (`317030`) reaches `3145EE` after passive and main-hand flat additions. The selected slot's key resolves against table 574. Key 1 or a missing row skips this stage. The row's +38 entity selects a 924-byte descriptor in table 1155. The tested descriptors have role 2 and bit 1 of +68 clear.
2. `6F7624` constructs a temporary object. `6F9290` prepares the empty options and `258598` builds the temporary statistics. With a local player in index 0, `258010 → 6FD894` searches table 574 in storage order by entity. `5844EC → 58576C` reads the **first matching** guardian's level from the player record's +108 container. A missing node returns 0. Do not key this lookup by display name.
3. `315898 → 6FD994` reads the player's source through +7D8. The ordinary term is source +589C plus the integer truncation of curve `2A1F` at the unsigned +72 gate plus the level contribution. `6FD668` computes row +54 plus the truncation of the float32 product of (row +58 × table 987 at level, unsigned +14) and 0.001. An absent level row gives only +54. Curve interpolation uses the current table 228.
4. `4EDEB4` sums the first temporary attack at +25CC and its secondary term at +25D4. `314669` stores this at player STAT +1B0. The extra term is zero for every local matrix case. That is a fixture observation. Preserve both terms in the general case. `254AA0` destroys the temporary actor. The normal base case releases 67 allocations with red zones intact.

The equipped rank is read separately when building the ordinary weapon panel. The player's source +72 gate is independent of either rank. The collection at `319A7E..319B00` reads two keys, obtains levels through `5844EC` and writes the separate progression value from +148. Use the same owned state on both paths when ranking valid candidates. Perturbing one path is a diagnostic test.

## Measured separation

These examples share the same two weapons, all armor, two Yang and six Yin slots, allocation and receiver. The active guardian is the first position, the second is 465 at rank 25 unless indicated. The gate is 22, giving 47. The first-six score assumes paid Water Sword contacts. No landing probability is estimated.

| Main ID | Equipped / registered | Source +589C | Spirit attack | Dual attack | Defense | First six |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 3 | 50 / 50 | 0 | 171 | 3,319 | 4,699 | 4,339 |
| 3 | 50 / 25 | 0 | 146 | 3,319 | 4,699 | 4,339 |
| 3 | 25 / 25 | 0 | 146 | 3,292 | 4,672 | 4,295 |
| 3 | 50 / 50 | 19 | 190 | 3,319 | 4,699 | 4,339 |
| 45 | 25 / 25 | 0 | 153 | 3,298 | 4,669 | 4,307 |
| 45 | 50 / 50 | 0 | 178 | 3,325 | 4,696 | 4,347 |

Changing only the secondary rank from 25 to 50 leaves the measured baseline unchanged. Repeating the original input after all changes reproduces the complete result. The observer checks 2 main records × 7 levels × 9 gates. All **126** temporary results agree with the independent expression, with 96 distinct totals. The two test IDs use style bit 1 and the fixed secondary uses bit 2. The fixtures fix progression and inventory. These levels and gates are arithmetic inputs, with no inference about unlocks, rank caps or menu legality.

## Reproduction and exclusions

`spirit_actor.py` provides a bounded allocator for the temporary native object. `spirit_context.py` binds the local owner and two-node registry only during the build. It restores overlapping receiver fields and verifies release. `spirit_attack.py` emits the current curve, gate and level rows, repeat and scalar controls in `spirit-attack.json`. Its native receipt includes the bounded call ranges. Peer sessions, owner state F3, extra actor channels, transformation, and translating guardian attack into a particular spell's damage require their own tests.
