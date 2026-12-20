# PC v2.02 equipment affix generation and reachability

This document records how the PC 2.0.2.0 game creates, modifies and validates
equipment affixes. It is the research basis for the inventory verdict and the
[EquipmentAffixLegality model](../../../../spec/equipment_affix_legality/README.md).
The bounds below apply to weapons, armor, accessories and soul cores. Scroll
finalization uses its own resource and verification contract.

The [equipment record lifecycle](equipment-record-lifecycle.md) documents the subsequent investigation from the owned array back to its writers. The observations below predate that census. Each witness retains its stated bounds. A historical match does not establish complete coverage of public sources or later edits.

## Evidence identity

The analysis used REA 6.4.0 and Ghidra 12.1.4, checked against the original
x86-64 instructions. RVAs are for PC 2.0.2.0. The analysis carrier SHA-256 is
`cda860c622303af8ed20d903830ad9a2beb935cb98233c995b4a4d2fd297046f`.
The offline receipts are below
`D:/Nioh3_v080_deliverables/deliverables/equipment-route-live-pc202-20261129/drop-call-graph/`.
Repository fixtures preserve published test vectors, including the previously
captured [five soul-core candidates and their original record](../../../../crates/nioh3-data/tests/fixtures/soul_core_offers_v202.json). Updates to this
research use the carrier, installed archives and retained fixtures.

## Paid smith replacement and public reward survival

The original smith menu resolves the selected effect to its installed group.
The quote uses the selected category and group, the base item price, rarity,
the displayed level capped at 180, and the static B339 coefficient of 0.5.
The material guard uses the old physical slot. The payment recomputes the
material vector after the selected slot is normalized, then consumes the
held inventory before the warehouse. The generator retains each accepted
choice in order and reserves the peak required stock and the total gold.
Forging a predecessor and tempering it spend from the same wallet.

The product table covers 1,501 equipment templates, 3,609 effect mappings,
1,152 groups, 17 categories and all six prices. The original functions gave
identical quotes for 133,578 base-price, rarity and level combinations and
6,912 group and rarity combinations. Eleven original paid-menu controls
cover both menus and each one-unit shortage. The ordinary choice cost
10,120 gold and the grace choice cost 32,220 gold.
See `rework-provenance/PC202_NATIVE_TEMPER_PRICE_DOMAIN.json` and
`BLACKSMITH_PAID_REAL_INVENTORY_CONTROLS.json`.

The enemy issue queue is provisional. World switch 0x76 enables an extra
soul-core opportunity even for an equipment investigation. The subsequent
substitution test at 0xA0C15C uses character TLV DF553103 and the installed
0x85C1 curve. Both September saves hold 162,761. This gives 30 percent
after the fixed contribution. Earlier runs with an empty counter gave
21 percent. A surviving copy must also pass Crucible selection and reach
the physical inventory. These later decisions share the original parent
clock with both rewards and all ordinary slots.

## Generation call chain

The weighted affix lottery is at `0x557F34`. The direct instruction census
confirmed 33 call sites in 25 functions. The item builder at `0x624CC4` has
11 confirmed call sites in ten functions. The census covers direct relative
calls and jumps at decoded instruction boundaries within unwind ranges.
The counts are not counts of gameplay sources. Indirect dispatch and
unresolved code ranges remain open.

| Route | Verified input or action |
| --- | --- |
| Reward and forge | The forge caller at `0x20C81E8` passes the context initializer output without extra source fields. The native forge path accepts equipment modes 1 through 3. Reward generation and forge share the affix lottery. |
| Ordinary drop | `0x624CC4` forwards a 12-byte source argument to context `+0x08..+0x13` and clears `+0x18`. Some upstream callers pass zeros. Source-profile builder `0x54E728` derives the bonus bit from source metadata `+0x9C` bit 2 and the multiplier bit from a nonzero source-state byte at `+0x367A`. |
| Hell conversion | `0x2285E58` selects an eligible existing drop. `0x2287870` retains its seed, uses the two low source flags, leaves the override and area zero, and sets context mode `+0x14 = 3`. The lottery uses the hell pool for the first replacement innate. |
| Append to occupied entries | `0x218E9E4`, `0x218ED9C` and `0x23553A0` can set the fourth argument. The lottery counts occupied entries before its placement loop. Replaying this transition requires the prior affixes. |
| Special context | `0x20E524C`, `0x21F7184` and `0xA3581C` write a float at `+0x1C`. In its special route, `0x2286F14` can use it in the chance of inserting an extra entry. This field is separate from the promotion and area inputs. |

### Inputs that change the affix result

- **Progression and environment.** Item, rarity, playthrough, the progression
  vector and the three runtime lane predicates feed the lottery. Random
  slots normally use the item's weight column. On qualifying accessories
  the single entry marked with `+0x0E & 0x40` uses column `0x29` and
  requires the player's eligible skills. The rest retain the item column.
  The area selector at
  `+0x18` is a full-width comparison in the class-5 weight branch.
- **Promotion.** In `0x1114750`, context bit `0x02` adds the source bonus
  from resource row `0xA0D5`, bit `0x01` multiplies by a difficulty-table
  float, and bit `0x04` overrides the threshold with context `+0x0C`.
  The difficulty reader uses a `0xDC`-byte row and reads the float at
  `+0x58` within the row following the table's eight-byte header.
  Original instruction tests cover all flag permutations. The installed-table
  and source bindings below supply the actual multiplier and override values.
- **Preferred grace.** `0x5577BC` checks the player's preferred effect and
  the weight gate. An eligible preference consumes one extra draw even
  when it misses. The effect ID and probability are read by separate
  accessors to accumulated player stat key `0xB11A`.
- **Placement.** The shared state tracks occupied groups, conflict masks and
  category capacity across ordered slot roles. Set and grace roles reserve
  masks and skip category charges. Matching display icons alone cannot
  determine whether two effects can coexist.

### Installed difficulty-table binding

The installed LFMB `archive_03.bin` contains the uncompressed table at ordinal
351 and archive offset `0x1F6000`. Its 1,328-byte payload starts with the word
`0x20042200` and a count of six `0xDC`-byte rows. The payload SHA-256 is
`40dcaeec30a72e870b38554234b9557ecb60c95f4eb4114bbb8e5dd26a2014dd`.
The float at row `+0x58` is `1.0` for classes 0–2 and `2.0` for classes
3–5. The first words in the same rows are `0, 0, 0, 60, 90, 120`.

The census covered 4,824 entries across 20 installed LFMB files. Of 58
matching sizes, two other tables had the same header
and stride, with 20 and 126 rows respectively. Their fields at `+0x58`
do not have the six-row difficulty table's profile. The same archive contains
five other parameter tables whose complete bytes match independent
captured controls. `load_inf_03.bin` confirms the table's ordinal,
decoded size and raw encoding. `DIFFICULTY_ARCHIVE_CENSUS.json` records
the three matches and the five full-byte controls.

The startup wrapper at `0x1C2FE55` loads the manager from RVA
`0x45B9E30`, the same global used by the promotion reader. The native
initializer at `0x1BD73EC` passes the address of manager `+0x10`
to `0x1B44A68` at call site `0x1BD7417`. The registrar resolves key
`0x3EF8` through `0x3F5BA0` and sends the resulting name and the same key to
`0x2948A98` with the slot's load callback. The installed `archive_08.bin`
dictionary at ordinal 0 resolves `0x3EF8` at record 1996 to the exact LFMO
name for ordinal 351 in `lfm_order_03.bin`. The promotion reader
`0x1114750` dereferences the corresponding slot. The repeatable binding is
in `DIFFICULTY_ARCHIVE_BINDING.json`, with the original instruction context
in `DIFFICULTY_KEY_SLOT_ASM.txt` and `DIFFICULTY_NAME_KEY_ASM.txt`.

`DIFFICULTY_ARCHIVE_NATIVE_REPLAY.json` records 864 positive threshold
comparisons across six rarities, six difficulty classes, eight flag
combinations and three item modes, plus three adverse controls replacing
`2.0` with `1.0`.
The original `0x1114750` instructions read the bound installed bytes through a
controlled manager layout. This verifies the address, decoding and arithmetic.
The product replays the two low promotion bits independently and together
for ordinary drop and hell conversion. The forge and reward paths keep the
default threshold.

For the motivating accessory case, `0x8E02` can have innate Effect Duration
`0xAAA9`. Adding Water Damage `0xE6FD` would consume a second place in
category `0x1F`, whose cap is one in the accessory pool. Group and mask
checks alone allow this pair. The capacity check also applies to other item
types using their own columns and caps. See [issue #57](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/issues/57).

## Post-generation writes

| Operation | Persisted effect |
| --- | --- |
| Level update | `0x5515AC` updates the stored level and invokes the slot normalizer. The normalizer can recompute values without changing the drawn effect. |
| Drop-time rarity increase | The only direct call to `0xA38B94` is `0x6274E4`, inside the drop factory. It uses the stored seed and the source's low promotion flags for eligible non-hell gear. This evidence applies to the drop being constructed. |
| Scroll upgrade | `0x22812BC` and `0x228157C` work on a 0xE8 record, consume a placeholder or append a grace, and can call `0x22868B0`. Their material IDs resolve to scrolls. Ordinary equipment uses 0xF0 records. |
| Blacksmith replacement | `0x10251C8` checks the applicable candidate pool, changes one slot, normalizes it, and preserves the seed. Ordinary and alternate pools have different guards. |
| Soul-core refresh | `0x20C926C` advances the 16-bit counter at record `+0x0C` on success, with no affix writes. |
| Soul-core commit | `0x20C92B8` writes the offered effect and roll to one slot, normalizes it, preserves the star marker, and advances the same counter. Insufficient cost leaves the record unchanged. |

The soul-core preview uses the pre-replacement record and selected slot,
excludes the old group, checks the player's unlocked groups, and draws
up to five offers in order. Each draw removes the selected group from the
remaining pool. A retained live fixture matches all five native IDs and
rolls in sequence. Separate original-instruction runs verify refresh and
commit, including denial and 16-bit wrap, using that before-record and an
observed candidate. The currency and normalization boundaries are stubbed
in the writer runs. Original normalization was checked separately.

## Scroll grace preference and the ten historical drops

Installed LFMB archive 03 member 1116 matches the shipped special-rule table
byte for byte. Member 582 matches the rule-conflict table. The sixty enabled
`0xB11A` rows encode twenty grace IDs at raw stat magnitudes 100, 150 and 300.
The native selection thresholds are 1000, 1500 and 3000. In the five type
classes, 0, 30, 60, 60 and 0 rows have a positive same-class acquisition
weight. Effect eligibility is a separate check. The enabled conflict row for
`0xB11A` prevents duplicate preference rules in a generated scroll.
`SCROLL_GRACE_RULE_BINDING.json` retains the checked payload hashes and rows.

At `0x1C29768`, the game requires the two player gates `+0x2C18` and
`+0x2BF4` before reading the three selected scroll rule IDs at `+0x2BE8`,
`+0x2BEA` and `+0x2BEC`. It reads rule stat key `+0x2C` and magnitude
`+0x18`, applies the stat through `0x1C085F8`, and for stat `0xB11A` stores
the preferred grace from rule `+0x32` in the accumulated stat node. The
selector `0x5577BC` checks the preferred row's weight, truncates the stat
and multiplies it by ten, and draws once against 10,000. A miss consumes that
draw before the normal grace lottery. The original slot loop reaches this
selector for rarity four or above in its grace branch. The REA and original
instruction receipts are in `rea-grace-stat-application-verified` and
`rea-grace-stat-application-asm`. Mission setup `0x1C2794C` sets the first
gate from the selected content row and calls `0x1BFA318`. That helper
copies the selected descriptor's rule vector and second gate into the
player fields above. The native mission initializer calls `0x1C2794C` at
`0x223B127` and immediately applies the rule stats to the player map at
`0x223B133`. See `rea-grace-stat-mission-gates` and
`rea-scroll-hell-manager-verified/VERIFIED_HELL_GATE_CALLERS_ASM.txt`.
A full class-3 scroll generation witness, seed `0xE6040001`, selects only
rule `0xC1A5` and supplies
`0x47EC` at threshold 1500. The acquisition and assembly receipts establish
reachability for a matching affix sequence. Historical activation and the
actual spawning enemy require independent contemporaneous evidence.

The original stat writer, accumulator, stat readers and selector also ran
against installed rule bytes in a bounded emulator. The two active gates
supply `0x47EC` and 150. Tickets 1499 and 1500 exercise the hit and miss
with exactly one preference draw. Closing either gate or clearing the rule
uses the original no-stat path. The harness controls hash-table lookups,
weight and the RNG ticket. See
`rea-grace-stat-mission-gates/NATIVE_SCROLL_PREFERENCE.json`.

## Recovered enemy reward source

The original September 26 breakpoint log records four rarity-four regular
builder calls with flags 5 and override 10,000. The packed source has low
word 2000 and source modifier 0x116. Another retained frame, item
`069B/6B52`, records flags 5, override 2000 and source modifier 0xA6. In all these frames the
lottery's separate area selector is zero. The aggregate records establish
that the branch ran. They preserve individual seed-to-argument identity
only where the capture includes both values.

`0x9D99F0` passes the eighth argument to `0x626AF4`. For an independently
spawned, eligible enemy its source flag at +0xD4 enables a secondary
equipment reward. The game resolves the actor's parameter row through
`0x134358` and stores it at actor+0xE8. Its kind is the DWORD at row+0x84.
The confirmed regular class-3/4 attempts are:

| Native actor kind | Guaranteed-threshold attempts | Difficulty-threshold attempts |
| --- | ---: | ---: |
| 2 | 2 | 0 |
| 3 | 1 | 1 |
| Other or absent row | 0 | 1 |

The first kind of attempt passes 10,000 at `0x626CC9`. The second passes
profile+0x1C at `0x626D18`, which is 2000 in these difficulty rows.
Both regular entry chances are 10,000. A separate fallback after all
appends fail has its own rarity restriction. Product witnesses use the
regular attempts. `0x110B380` sets bit 4, stores the threshold, and sends
reward selector ID `0x3D99` to the ordinary item builder. The original
code emitted both observed 12-byte argument sequences exactly.

The selector resolves archive 03 members 1130 and 639. Its category mask
is 0x0F. On its F985 preference branch, types 1–16 select melee subtypes,
17 selects ranged weapons, 18–22 select five armor slots, and 23 selects
accessories (mode 3, type 0x2D32). Melee types come from member 992,
ranged types from member 57. The original `0x1112400` enumerates 3,362
installed item rows. Mode, item flags, ordinary-world eligibility,
discovery, edition, signed level threshold, progression and positive
weight determine admission. A selected subtype alone cannot supply a
positive result.

The R4 selector uses the signed minimum at item+0x174, ideal at +0x176
and upper endpoint at +0xAC. A zero minimum is a sentinel. The +0x170
minimum is specific to rarity three. Two accessories (4987 and A05E)
have zero in the R3 column and legitimate R4 minima 144 and 140.
Source, item and seed selections share one RNG. The original preference
ticket, weighted item ticket and final seed draw were run consecutively,
without injecting a winner, for all five original seed words. Over all
65,536 low halves of the final LCG state, any four consecutive item-ticket
outputs cover the minimum 50-percent preference threshold for any final
seed. The installed candidate pools supply at least five such cells for
each positive unit of weight. The proof and original runs are retained
in `rework-promotion/ALL_EQUIPMENT_JOINT_SEED_COVERAGE.json` and
`rework-promotion/FIVE_ORIGINAL_JOINT_RNG_SEED_REPLAYS.json`.

The selection level is independent of the item's displayed level. Original
`0x54F38C` maps all 65,536 possible inputs to the packed source word.
Exactly 170–65,535 produce the observed 2000. All five questioned items
have positive weight across that interval. The actual draw can select
each one at 170 and at 561, an independently observed challenge level.
The equipment progress threshold for C928 is 7000. The original rejects
6999, missing discovery, and a missing DLC8 entitlement. September 7
and 9 saves of the same character independently contain the weapon
discovery nodes for C928, A36B and DC25. The acquisition map is the 4,096
entry collection tagged `B4801375`. Absent or malformed collections
cannot establish a required unlock.

## Binding the same scroll and enemy

The PC v2.02 mission installs F985 and B11A from one selected scroll.
Each of the 23 positive item preferences can coexist with each of the
60 grace preferences or with no grace in classes 3 and 4. For every one
of these 2,806 pairs the stored seed regenerates a solo, independent
Crucible Wraith with positive enemy weight +0x244 and installed enemy
kind 3. Original actor construction, the fresh unsuppressed mission
selector and the source builder were executed for the same 2,806
occurrences. All produced +0xD4=1. Suppression, missing parentless
eligibility, a regular mission, a lower class and clearing possession
reject the corresponding controls. The fixture records a witness for
the rule combination and enemy. It makes no claim to recover the
historical player's specific scroll seed.

Hell conversion uses a different gate. Installed geometry for world
resource 0xB5CB8C70 selects region 200 at (217097,15000,220261) on
terrain 55. The terrain, occupied original shape, active region and
scroll rule can occur together. The original dispatcher enters
`0x2285E58` there. An outside position, region mismatch or an inactive
scroll fails the gate. The native converter retains the seed, consumes
the source's low flags, uses mode 3, and can read B11A. One complete
scroll and enemy witness exists for all 150 positive-weight
class/rule pairs (0, 30, 60, 60, 0 across classes 1–5).

## Replay of the disputed records

The independent oracle runs the original PC 2.0.2.0 code at `0x557F34`
and the original sorted record writer at `0x5515FC` with the installed
resources and the original seed RNG. Expected rows come from the retained
inventory. Opposite scratch inputs to `0x551314/0x551340` identify
which bits the writer owns. In each 24-byte slot, offsets 2, 3, 15 and 19
are preserved scratch bytes. At offset 18 the writer owns bit zero.
Every other bit, including inheritance, slot-role and star marker bits,
is checked at every one of the seven physical positions. The complete
stored seed must end in `0001`.

| Source and context | Item / seed | Original result |
| --- | --- | --- |
| Normal reward, flags 5, 10,000, fixed set | C928/E93B, E696/2855, A36B/D4CF, DC25/74FF | Seven slots each |
| Normal reward, flags 5, 10,000, C1A5 | 9BB6/682F | Seven slots. Its ticket is 8920. The diagnostic minimum of 8921 is not an input from this source. |
| Hell conversion, flags 1, mode 3, C1A5 | 4BF7/2F50, 4BF7/794B, 93A0/403F, 93A0/49B0 | Seven slots each. The two 93A0 precursors are distinct original regular drops followed by conversion. |
| Ordinary, flags 0, C1A5 | 4BF7/04BE, 9C3C/1536, 67F8/47A2, F523/86C4, 5095/FBF4, 1B0F/A8A9, E61E/2A6B, 01A8/D974 | Seven slots each |
| Ordinary, flags 3, C1A5 | E29B/6EAB | Seven slots. The 2600 calculation supplies an alternative reachable witness. |
| Captured regular reward control, flags 5, 2000 | 069B/6B52 | Seven slots |

C1A5 contributes preferred effect 47EC at 150.0 (ticket threshold 1500).
All 18 disputed rows and the separately recorded 2000 control matched
every original-written slot bit. Five single-input faults change the
expected physical slots. Across the full historical collection 110/110
have an original affix witness. Two are deliberate item-creation controls.
A separate 900-case original snapshot corpus also matches, including its
20 empty outcomes. Exactly three case-specific full context captures are
available in the 19-case regression. Other rows establish reachability
under the stated conditions, not a unique history.

## What the inventory can conclude

The normal inventory and prepared-save previews use the same source
selection and seven-slot replay. A proven native writer conflict is
reported with the affected slots. A compatible layout by itself leaves
the verdict pending. Separate legitimate routes can produce the same
record, and on-disk equipment omits the spawning actor, active scroll and
frame's platform license word.

DLC8 corresponds to Steam app 4003950, Hell Rising. The original platform
manager checks both entitlement and installation. Independent, same-account
August completion receipts include DLC-only solo play. Three different
ordinary item returns and 47 previously held DLC8 items corroborate
historical availability. The 64-byte character grant array at TLV AD029E66 is independent of item
discovery. The original setter at 0x2181AD3 can activate an entry only
after the platform reports ownership and installation of that same ID.
The isolated September 7 and 9 saves both carry grants 0, 1, 2, 3, 8, 10
and 11. This establishes an available DLC8 history for C928 without
inferring licensing from the weapon being audited. An absent, malformed or
unset grant leaves a complete DLC-dependent affix match pending. The game
does not serialize a dated receipt for the September 26 platform query.

### A single source stream for the five guaranteed rewards

The original class-three dispatch from 0x626C1A resolves a possessed actor,
runs the reward chance, picks reinforcement and level, selects a type and
item, draws the stored seed and passes the 52-byte affix context to the
builder. The source curve maps challenge 561 to level 175 and base +18.
Thirty runs across the five retained records reproduced their exact
item, R4, level 170, reinforcement (+20, +17, +17, +19, +18 in capture
order), stored seed and all context bytes. The independent original
source run is recorded in `rework-promotion/ORIGINAL_SOURCE_HEADER_RNG_REPLAY.json`.
The regular weighted attempt supplies 2,000 and the guaranteed attempt
supplies 10,000. The diagnostic cutoff 8,921 does not identify a caller.

On class four the original first attempts R5. The threshold is 2,000 at
internal index -1, 2,320 at index 7, and 2,720 at index 17. These are
the results of the installed profile and its character stat. Forty-eight
original accessor runs cover both clamps. Thirty fourth-cycle source runs
reach R4 with the requested item and stored seed and use the level from
that cycle. Eight controls exercise both R4 and R5. The fourth-cycle
checks do not establish a fourth-cycle origin for a historical level-170
record. The low half of the source RNG and the item-selection weights
matter when proving a particular combination of level, reinforcement
and seed. See `rework-promotion/ORIGINAL_CLASS4_RARITY_AND_HEADER.json`.

### Post-generation transitions

Ordinary tempering at 0x20CBB0C releases the selected slot, checks the
other groups and both conflict masks, and charges their category usage.
It filters the item column, selects one option per group by greatest
normalized value, and takes the fixed rarity quote roll. It does not read
the candidate's initial rarity weight. The retained rarity-one 1AFD/54E0
weapon had 101 native options, including E81D at roll 49, whose rarity-one
drop weight is zero. Original payment and commit change only the chosen
affix and normalize it. The cost was 10,120. All normalizable group manuals
are free in this installed build (1,152 group rows). For accessory 8E02
with its locked AAA9, all three mutable regular slots exclude E6FD. A
physical-slot test also excludes it from the grace path.

Grace tempering at 0x20CBE88 is a separate option generator. The existing
grace and the replacement must satisfy the grace tier from 0x1BBE818.
The original checks the saved difficulty tag A6C2D359 at player+0x45,
the slot lock and star marker, and consumes a scoped draw from the full
equipment seed, counter and all seven existing slots. The retained F5CA/05B3
armor received 590C at roll 99 from 5012, at a cost of 32,220. The regular
and grace paths keep the record seed and counter. Insufficient funds,
missing materials, repeating a group and selecting a locked slot all have
original negative controls. Full original outputs for both are fixtures.

The captured soul-core menu is a transformation preview. A single
before-record, selected slot, current counter, known group unlocks and
player state determine these five ordered effect/roll pairs:
63392/76, 7159/79, 1463/86, 33940/70, 54581/64. Refresh advances the
counter; commit consumes one offered row and retains the slot marker.
The original menu made 1,374 group queries for 301 distinct groups. The
player's current replacement group map is a separate 2,000-entry TLV
1798DF25. Its 664B1257 field can be set or cleared as items are acquired.
A known current state can witness a possible route. It cannot identify
the historical state from the final item. The original freshly generated
3DA6/3B90 has counter zero. Seventy paid refreshes at 15,000 leave its
seven affixes untouched and reproduce the captured counter 70. Each of
five independent original commits with cost 24,252 produces counter 71.
The protected inventory also replays 30 original consecutive two-commit
outcomes, including repeats on the same slot. Two distinct action
sequences produced the same complete 240-byte record. The search tries
a change of each differing slot and one intermediate soul-core offer.
Longer or differently interleaved histories without a witness remain
unverified.

The soul-core menu captures a paid replacement. The active Stone of Penance
+7 is a separate game mechanic. The original stone picker at 0x1D68870
requires item mode 3 and subtype 0x2D32. Armor shares mode 3 and is
ineligible. Calling the internal deposit helper with an armor record can
produce repeated groups, but provides no player-accessible witness.

On the retained accessory 47D6/438D, the original third-cycle +7 deposit
(0x218ED9C) retains the three R1 IDs and rolls, appends 03E9 at roll 95
and the grace 4192, and builds the R4 descriptor with the same seed.
For 8E02/62E5 the R0 to R4 pass retains locked AAA9 and excludes E6FD.
Both 240-byte pairs and the ambient seed are recorded in the versioned
penance regression. The append pass starts with an empty list of new
groups but debits old physical entries against category capacity as it
visits each slot. The old rolls are not resampled. The scan uses actual
accessories only and distinguishes the original and transformed stored
descriptors. The scroll appender at 0x23553A0 writes a 0xE8 scroll.

At maturity 0x218E814 selects the transformed descriptor (0x21685E8),
restores ownership and serial, and inserts it through 0x54D324 into the
normal 2,500-slot 0xF0 inventory. Cancellation at 0x218F384 selects the
original instead. Three original returns include retained 47D6/438D,
the 8E02 control, and 19E8/788A. On the last accessory, old 44BA and new
1CE2 share a conflict mask across two different categories. A rule that
compares the retained groups against every added group falsely rejects it.

Nine actual fourth-cycle deposits per accessory cover R4 to R5 and R5 to
R5. 47D6 kept its existing grace 4192 and acquired two copies of BABD.
8E02 acquired two copies of 7ECE. 19E8 eventually had three copies of
4192. Each original return wrote an ordinary inventory record. All seven
physical slots survived later returns when full. The game counts role-0
ordinary entries against capacity while a role-2 grace consumes no such
place. Across all 102 accessory rows and all six rarities, 8E02's
category 31 capacity is one. Its locked ordinary AAA9 spends it before
any E6FD could be drawn. The IDs sharing a screen icon alone cannot
determine legality.

The player deposit object is the uniquely tagged 0x6812BF0E block.
0xE88136AC, 0x59BE5208, 0x8EDF983F and 0x0973C954 store the active flag,
cycle, stage and meter. FF638AE9 stores six separate completion maxima.
The native update takes the maximum on maturity. Both November 30 files
recorded cycle 3, stage 7, meter 602770 and completion [2,7,0,0,0,0].
The actual deposited item was 4987/A9F4, R4, level 170 +26. The original
and projected descriptors had the same five affixes. Both September
files had no active stone. The original files kept their hashes.

The ordinary drop branch reads the active stone stage through 0x218CE8C
and 0x218CF4C where the mission allows it. The rare-grade accessor
0xA105B0 separately reads the character component's signed +0x508
index. Its constructor sets -1. The original effect handler at 0x819400
takes the maximum active strength of equipment effect group E538 (Ethereal
Item Drop Rate). With the equipment effect absent, the fourth-cycle
2000/10000 roll was identical with the stone off and at +7. Applying
E538 strength 7 gave 2320 in both stone states. Strength 9 gave 2400.
The stone can still affect ordinary drops in eligible missions.
The separate 3,265 native accessory runs cover 32 seeds per installed
accessory row and one retained seed. The native receipts are
`ALL_GENUINE_ACCESSORY_ORACLE.json` and
`NATIVE_PENANCE_VS_EQUIPMENT_DROP_RATE.json` under `rework-post-generation`.

## Acquisition evidence and the inventory verdict

0x2282050 produces a natural scroll seed from two ordered draws of one
LCG and masks the result to 28 bits. The low half cannot be zero. The
earlier 0x91000000-range certificates exercised the scroll model but had
no natural seed preimage. Each replacement certificate stores an actual
ambient seed and reproduces the emitted scroll seed, a qualifying
parentless enemy and both local preferences in the same arena (region 200).
The original game code reproduced all 2,806 combinations across cycles
three and four and 16 branch controls. The 150 independent crucible/grace
pairs also start with an acquired seed.

A challenge, spawn, grade, ID, reinforcement, and stored equipment seed
must be reachable together. A raw item-constructor replay proves only a
suffix of that chain. A destructive control changed the reinforcement
of C928/E93B to 65535 and left all seven physical affixes intact. Header
matching must reject that source. The original constructor writes the
clipped current level at +6 and the unclipped level at +8. A legitimate
fourth-cycle 189 stores (180,189). The shrine can separately raise the
observed 3DA6 from 167 to 170 while preserving +8. The original
0x20CCD98 accepted the paid upgrade (178320 and no reinforcement
material) and rejected a short wallet, level 171, a downgrade and an
armor row.

The historical 110 inventory entries comprise 107 distinct item/seed
pairs. Of 34 entries matched to original issuer header records, nine
have an ordinary enemy stack, one has the 2000-threshold special
reward stack, 16 lack the parent frame, three have only a conversion
return, four cover two natural-to-hell pairs, and one repeats a
captured original in an explicitly reinserted clone. Original affix
builder output can match legitimate and manually reinserted records
identically. The scope of the 110-slot comparison is the affix writer.

Ordinary enemy dispatch also has 24 item-source slots. The regular
0x3D99 slot shares a selector ID with the special reward but reaches
0x11113A0 for rarity, then rolls reinforcement, level, the weighted
target and its seed. Its later 0xA4E730 can clear reinforcement on
R3 non-soul-core items. Two retained traces entered the constructor at
+18 and the inventory retained +0. Slot flags and a valid rarity table
alone cannot witness a final item. The mission constructor first reads
entity +0x128. All 130 installed mission rows set +0x4C to 100 percent.
0x116 comes from the local player's equipment-drop modifiers. The
separate scroll terrain check resolves region 200.

The enemy's +0x367A byte supplies both source +0x25 and its copy +0xD7.
When set, the ordinary source uses a 1.5 slot multiplier and adds 1000
to the divine rarity trial. The original inactive stone adds zero.
Stages +0, +5 and +7 add 100, 600 and 800 respectively. A separate actor
effect contributes up to 525. When world setting 0x7F is on, this enemy
makes one forced-divine trial and one general rarity roll both with and
without a stone. When it is off, the forced trial is skipped and the
general R4 result is reduced to R3. A separate R3 reinforcement check
can consume one more draw after the equipment seed. The previous 60
results isolated the suffix with D7 disabled. They do not count as
complete ordinary acquisitions.

The coupled original ran the area and force endpoints and the recorded
modifier value on a single parent RNG. At challenge 561 it matched all
source-owned slots and headers in 63 of 110 retained records with no
stone and 64 with +7. The additional record was index 33, item C937.
The unstoned set contains 51 eleven-draw and 12 twelve-draw outcomes.
Opposite world-permission controls used the same general-rarity ticket.
These are slot-entry results for high-water rank two. With the actual
third-journey high-water byte and +28 equipment statistic, only two
of those original no-stone starting states and three of the +7 starting
states still emitted the intended items. New start states reproduce
67 slot-entry outputs in each stone condition. The upstream public
enemy vector and pickup are separate checks. The raw inventory does
not preserve the historical pre-kill RNG.
See `rework-provenance/ORDINARY_D7_FINAL_IMPORT_MATRIX.json` and
`rework-provenance/CORRELATED_D7_WORLD_RARITY_127_CONTROLS.json`.

The forced reward uses a different entry. In the original third-cycle
kind-3 execution the global RNG started at 035D99E7. The first reward
8B54 used the 10000 affix threshold and entered the output queue.
Starting at the untouched 94B36AD4, the second reward, 069B/6B52,
used 2000. Its promotion ticket was 5900 and correctly missed. The
nine plus nine draws yielded the observed level 170, reinforcement +17,
full seed 6B520001 and all seven slots. Forcing the first threshold
on this record changes slot one. In the historical frame the source
modifier was A6. The alternative ordinary-world scroll source yielded
116. See `rework-promotion/ORIGINAL_CONTIGUOUS_SECOND_REWARD.json`.

For the ordinary world-to-scroll transition, the regenerated rank and
base chance admitted the four traced scrolls on all 517 positive
installed enemy rows. The other 11 rows rejected ordinary issuance
and accepted the original 0x43 actor exception. The captured cleared
E604/00990DE5 donor had a native challenge of 561. The entire serial
lookup and merge succeeded for the four scrolls across all eleven
possible historical mission levels (44 original checks). The selected
scroll kept its seed and original level at +0x10 and acquired 561 at
+0x12. Missing the donor, a cross-tier donor and an uncleared base
failed. See `rework-promotion/ORIGINAL_SCROLL_DONOR_PAIR_44.json`.

The inventory exposes a distinct pending reason when all seven slots
replay but initial acquisition has not been established. A proved later
operation can still be shown in that state. A positive verdict requires
the source and the writer to share the same equipment record.

### Fixed campaign origins and saved reinforcement progress

On journey three the installed Chokodo mission (19EA, challenge 544) places
the ordinary 3DDDF at rows 7 and 15 of its field map. Hamamatsu (0034,
challenge 384) places 774DF at row 62. Their native scroll slots use the
same five weights, 0/4000/4800/720/480. A positive rank draw of at least
4001 followed by a chance draw below 200 suffices with the miss counter
at zero. The same roll sequence issues the scroll seed. Across all 23
subtypes and 61 grace preference settings, 1,402 combinations came from
Chokodo and one from Hamamatsu. A second Chokodo kill beginning at
F1E87A9B issued a distinct challenge-561 donor, seed 04B58961. In all
1,403 original fusion runs the two serials were distinct, the base had
been cleared, and the original seed and base level survived the merge.
A missing donor, a previously revealed result in the wrong state and a
cross-tier donor were checked separately. The character journal record
5E2C51C8 stores mission selection and per-journey settlement separately.
Both retained characters had settled the two normal missions. Chokodo
also requires content grant 8 and its local-world 0x217 enable flag.
The source can be reacquired after its earlier donor has been consumed.
See `rework-promotion/ALL_1403_FIXED_STAGE_NATIVE_561_FUSIONS.json`
and `rework-promotion/FIXED_CHOKODO_UNMODIFIED_561_DONOR.json`.

The two character archives independently give active journey 3, rank high
water 3 (382D9CE4), progression 3 (A6C2D359), highest equipment +28
and highest soul-core +8 (indices DB and DC of 36F6C11E). A native
table +3 boost skips the two progress rolls. Otherwise an eligible
journey consumes both rolls even when they add zero. For third-journey
equipment the initial cap is 21 and the correction cap is 30. Independent
comparison of 12,800 original calls covered every reinforcement kind,
four flag combinations, three progression-statistic values and five
challenge-curve results. The old rank-two clocks describe that earlier
condition and cannot certify these two archives. With the archived rank,
C928, E696, A36B, DC25, 9BB6 and E29B all reached the first forced
reward. 069B required both emissions on one 22-draw stream. The first
entry point at 626CC9 passes 10000. The second at 626D18 passes 2000
for this third-journey kind-3 actor. For E29B the first reward gives a
complete alternative to the earlier untraced flags-3 affix input. The
native queue contents, headers and all seven slots are recorded in
`rework-promotion/ALL_SEVEN_FIXED_SOURCE_AUTHENTIC_RANK3.json`.
The fixed ordinary slot also issued 9C3C/1536 at +24 and E61E/2A6B at
+21 on separate 13-draw streams.

### Mixed random slots on skill-capable accessories

In PC 2.02, `0x9DEC1C` requires item kind `0x2D32` and item flag
`0x1000`. The six rarity rows each reserve one slot at `+0x28`.
The original lottery at `0x557F34` marks that entry with `+0x0E`
bit `0x40` and dispatches only that entry to weight column `0x29`.
The other random entries use item `+0x15C`, usually `0x28` and
occasionally `0x27`. The normalizer carries the full entry through the
sort, including the bit. The category writer at `0x921120` uses rarity
capacity one for category 26. All weighted skill-slot rows use that
category, including the Scampuss capacity row `0x3DA6`. The ordinary
rows for Glory, Wind Resistance, Poison Damage Taken over Time and
Ranged Damage on the reported templates have weight only in `0x28`.

The original skill filter at `0x5531F0` reads the effect group's
`+0x14` skill key, checks kind two (`+0xB9 == 2`) in `STONE_TABLE_130`,
and admits the skill if either the learned bit (`0x555EB8` from save TLV
`0x9BB231A2` tag `0xCC03F7B1`) is set or the unlearned candidate builder
(`0x5549E8` -> `0x5545AC` -> `0x554E6C`) returns zero. All 44 restricted
skills have `+0xA2 == 1`, `+0xB9 == 2`, and zero in the linked-skill,
unlock-route, counter, playthrough-threshold, and explicit-unlock columns.
The 17 rows with `+0x40 == 0` enter only when learned; the 27 rows with
`+0x40 == 4` check mission journal flags (`0x5E2C51C8` tag `0xE2B8A671`
for `0x9BE4`, `0xE18C`, `0xD759`), DLC grant 8 (`0xAD029E66` index 8),
and primary skill-tree parent edges (`03.bin` assets `0x0113` and `0x23A1`).
Four unlearned skills (`0x1A53`, `0x805C`, `0xB84C`, `0xFA50`) are open
even on an empty retail save. Save-backed seed search and live search now
reconstruct `admitted_skills` directly from the save and run the full
seven-slot generator (`prepare_reward_with_skills`), while static rule
auditing validates the marked `0x40` slot directly against `skill_pool`
without flagging legal items as pending.

### Entry value normalization (`0x5518A8`) and record flags (`0x20000` / `0x400000`)

The PC v2.02 equipment entry normalizer is `0x5518A8` (17 direct call sites).
It caps roll at 100, reads five `u16` columns from `level_curve` via `0x551B40`
and its cold branch `0x19D1CBA` (covering 182 stock effects using selectors 3
and 4), computes the base value via `0x551A48`, and then applies either the
accessory interpolation (`0x550484`, when `item[+0x182] == 3 && item[+0x60] == 0x2D32`)
or the inline familiarity bonus (`0x55196D..0x5519B9`: `fam_base + (scale * fam_slope) / 1000`,
truncated toward zero, setting entry `+0x0E` bit `0x10` when nonzero).
Weapons carry familiarity at rarities 0–5; non-accessory armor only at rarities 4–5;
accessories and soul cores have cap zero.

Record `+0x18` bit 17 (`0x0002_0000`) is the inventory Favourite mark
("Add/Remove Favourite Item List", `0x1DE8DA8`), not a blacksmith flag, and
is excluded from `SPECIAL_RECORD_FLAGS`. Bit 22 (`0x0040_0000`) is written by
the authored reward constructor `0xDE3358` (archive 03 member 403, 997 rows).
Ordinary blacksmith tempering (`0x20CBB0C`) strictly enforces group conflicts
and category capacity while omitting initial rarity weight; Stone of Penance
(`0x218ED9C`) preserves earlier-rarity rolls/pools on R4/R5 accessories,
restarts the exclusion-mask list on append, and can add extra graces up to
seven slots or carry authored two-star R3 pairs while still charging category
budgets and rewriting consistent group/category markers.

The regression uses the [mixed-slot archive controls](../../../../crates/nioh3-data/tests/fixtures/equipment_mixed_skill_slots_v202.json).
The two matching item templates verify the independent pools and
preservation of the original slot bytes. The archived `04B0` record
has inconsistent group markers and remains a negative control.
The [protected save test](../../../../crates/nioh3-protected/tests/host_character_edit.rs)
also verifies that Archer Waistguard star row `0xCDCC` at level 170
and rarity four takes its highest value 240 at roll 100. The
old slot's roll 96 instead yields 232.

### Fixed soul-core drops and replacement

Hamamatsu's placed BC496 drops fixed reward 6403 (3DA6, group 4611).
The second-journey B3FE mission places BCC5B, which drops 5F20 (824E,
group 4CFA). Both slots read the active journey's 0x76 enable flag
(page byte 117), roll a provisional grade for the item level, and roll
the final core grade against the character's collection history. The
serialized group rows are independent of learned replacement-affix
groups. Source byte +0x24 blocks issuance in both scenes. The final
positive R3 roll advances the parent and preserves a mode-9 core's +.
These transitions and the fixed reward draw agreed at every draw with
1,026 original emissions across five world, luck and character settings.

The installed code issued 3DA6/3B90 at R3, raw level 167, +0 and counter
zero. The separately captured menu showed level 170 and counter 70.
The shrine can produce that display level while preserving raw 167,
and 70 paid refreshes leave the slots unchanged. From the captured state,
choosing any of its five options commits that exact slot and raises the
counter to 71. The distinct 824E/18D9 archive item was issued at R3,
160 +4. Both original item headers and seven-slot results were reproduced
at the endpoint luck floors 2050/8100 and with the genuine no-stone and
+7 inputs. Stage +7 adds 800 to the force threshold in both missions.
See `rework-provenance/FIXED_SOUL_SCALAR_NATIVE_PARITY.json` and
`rework-provenance/FIXED_SOUL_FULL_HEADER_AND_SLOTS_STONE_LUCK_CORNERS.json`.

A source-level comparison inside slot eight does not establish that its
RNG state can be reached after slots zero through seven. A nonempty
zero-probability slot consumes a draw, whereas a missing reward key
skips it. B3FE, challenge 340 on journey two, produces an 824E predecessor
from the beginning of the enemy's slot vector. Only the DLC8 grant
admits this mission. For 3DA6 the complete prefix uses base-game 0F7F
on journey three at challenge 416. This mission places the same BC496
enemy. The native runs cover luck 0–200, 200–400 and 400–800, including
the saturated curve above 800. In each interval the previously enabled
slots miss on their ordinary weighted chances and the selected slot
passes. Each case was run with no stone, positive optional rarity,
and +7. The protected worker uses the same prior-slot maxima and
target-slot minima. Its 40 replay vectors include the slot-zero RNG,
the eighth-slot RNG and the end state. The earlier Hamamatsu result
remains an independent within-slot comparison.

The protected worker reads the shrine currency from 571E4459 (+0x20).
The original pickup and shrine selector resolved the same new inventory
serial. With the archived group level 170 and the DA statistic at 180,
raising 167 to 170 cost 37,440. A controlled lower group and statistic
at 167 cost 178,320 for the same change. The scoped original pricing
oracle checked 3,240 refresh, commit and level costs. In the archived
scenario, raising the level, then refreshing 70 times and committing
once costs 1,111,692. The counter and ordered menu must belong to that
same predecessor. See `rework-provenance/FIXED_SOUL_FROM_ZERO_PRODUCT_PROFILES.json`,
`rework-provenance/SOUL_FIXED_PUBLIC_PICKUP_AND_SHRINE_CHANGE.json`
and `rework-provenance/PC202_SOUL_MENU_PRICE_CHECKS.json`.

### Native forge issuance

The forge menu 0x20C8870 admits a learned or freely open recipe,
grades 0 through 4, sufficient gold and adequate materials across both
inventory banks. Native grade multipliers are 1, 2, 10, 50 and 250.
The 930 original recipe rows yield 378 melee, 27 ranged and 525 armor
or accessory templates. For every recipe the selected grade is the
output grade. The initial reinforcement is zero, one parent draw makes
the seed, and the stored item has bit 8 set at +0x18. No historical
record in the 110-drop corpus has that flag.

The component's saved maximum challenge comes from 0x122C2F69.
The forge uses the greatest of one, that value and the bonuses earned
in the 34 first-journey rows of archive member 603. Each row compares
a distinct saved activity count with its first threshold. Its reward
column is +0x8C. The serializer at 0x1054721 and reader at 0x103CEDB
bind the 64-row 42FF28A9 directory, including each 4939E9B7 key and
AC7534D2 count. Both retained characters had a bonus of 185. One below
and exactly at each activity threshold were checked in the native menu.
The 136 controls include zero and the last threshold as well.

The additional original menu sweep covered all ranks 1–185, 152
equipment levels and 88,920 original prices. The entire rank domain
has 200 distinct equipment levels. Original issue and ordinary
inventory placement were checked at saved ranks 1, 36 and 184.
See `rework-provenance/FORGE_EARLY_ORIGINAL_MENU_BOUNDARIES.json`,
`rework-provenance/FORGE_EARLY_FEE_AND_ISSUE.json` and
`rework-provenance/FORGE_EARLY_COUNTER_SERIALIZER.json`.
Above the first-journey bonus ceiling of 185 the saved rank alone
determines the forge level. The installed
menu was executed at each saved rank from 185 through 65535. It returned
49 equipment levels. The fee combines the item's base price, the grade
multiplier and the price row for its forge level using binary32
arithmetic. 28,665 original menu prices cover all 117 distinct base
prices, all 49 levels and five rarities. Every one of the 930 recipes
was additionally checked at level 175, the observed outcome of rank 565.

The archived role had learned D716. Native issuance generated 8D5B,
R3, 175 +0, seed DCC3. The original ordinary inventory stored the same
seven slots as the independently captured item. FDEB issued C009 at R0,
R3 and R4. The price boundary for D716 was 102212 gold. One gold short,
missing materials, a missing or unopened recipe and R5 each refused
issuance. In the encrypted save regression all four original records
receive a complete verdict with sufficient resources. Deleting an
opening flag or material, or reducing the wallet, removes only the
applicable witnesses. See `rework-provenance/FORGE_TRUE_SAVE_MENU_TO_STORAGE.json`
and `rework-provenance/PC202_FORGE_PRICE_DOMAIN_CHECKS.json`.

| Verification | Result |
| --- | --- |
| Positive selector pools | All 23 types and 3,362 rows. Base yields 566/858 with no/all discovery. DLC8 yields 605/957. The verified character's historical grants and discovery admit 958. |
| Encrypted inventory | The normal save job reads all 18 cases together, repeats with the prior discovery map removed and checks that both encrypted files keep their bytes. |
| Historical affix replay | 110 of 110 retained records reproduce their seven slots. This measures the affix writer. Individual complete acquisition witnesses are tracked separately. Removing only the DLC8 grant keeps C928 pending. Removing discovery independently keeps the acquisition-gated weapons pending. |
| Model | TLC explored 1,759,659 distinct states at depth 20 and detected all 60 injected faults. The model covers stored-roll values, the recurring stone protocol, saved reinforcement clocks and core payments. Negative controls include receipt of unavailable content, an impossible source header, a non-acquirable scroll seed, discarding retained slots, skipping maturity and writing past a full record. |
| Native inputs and outputs | 19 positive complete-token comparisons, five parameter faults, full 110-case original replay and independent 900-case original snapshot comparison. |

The source-backed regression is in
[the data crate](../../../../crates/nioh3-data/tests/equipment_generation.rs).
The runner records the original comparisons under
`rework-provenance/FULL_NATIVE_LOOP_REPLAY.json` and
`rework-provenance/ALL_110_ORIGINAL_LOOP_REPLAY.json`. Source-specific
evidence includes `rework-promotion/NATIVE_FORCED_DISPATCH_AND_LEVELS.json`,
`rework-promotion/HISTORICAL_SELECTOR_LEVEL_INVERSE.json`,
`rework-promotion/NATIVE_COMPLETE_SELECTOR_MATRIX.json`,
`rework-hell-pair/NATIVE_COMBINED_DROP_2806.json` and
`rework-hell-pair/NATIVE_INSTALLED_SCROLL_GEOMETRY.json`. The product
population report is `rework-slot-bytes/inventory-with-history/INVENTORY_NATIVE_WITH_GRANTS.json`.
The original code ran offline against controlled manager and service inputs.
An independent capture or a reachable predecessor is still needed to attribute
a specific later edit, append, inheritance or replacement to a particular item.
