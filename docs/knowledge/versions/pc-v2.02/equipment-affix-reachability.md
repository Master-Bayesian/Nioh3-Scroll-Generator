# PC v2.02 equipment affix generation and reachability

This document records how the PC 2.0.2.0 game creates, modifies and validates
equipment affixes. It is the research basis for the inventory verdict and the
[EquipmentAffixLegality model](../../../../spec/equipment_affix_legality/README.md).
The bounds below apply to weapons, armor, accessories and soul cores. Scroll
finalization uses its own resource and verification contract.

## Evidence identity

The analysis used REA 6.4.0 and Ghidra 12.1.4, checked against the original
x86-64 instructions. RVAs are for PC 2.0.2.0. The analysis carrier SHA-256 is
`cda860c622303af8ed20d903830ad9a2beb935cb98233c995b4a4d2fd297046f`.
The offline receipts are below
`D:/Nioh3_v080_deliverables/deliverables/equipment-route-live-pc202-20261129/drop-call-graph/`.
Repository fixtures preserve published test vectors, including the previously
captured [five soul-core candidates and their original record](../../../../crates/nioh3-data/tests/fixtures/soul_core_offers_v202.json). Updates to this
research use the carrier, installed archives and retained fixtures.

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
  slots use the item's weight column. Native restricted items use column
  `0x29` and require the player's eligible skills. The area selector at
  `+0x18` is a full-width comparison in the class-5 weight branch.
- **Promotion.** In `0x1114750`, context bit `0x02` adds the source bonus
  from resource row `0xA0D5`, bit `0x01` multiplies by a difficulty-table
  float, and bit `0x04` overrides the threshold with context `+0x0C`.
  The difficulty reader uses a `0xDC`-byte row and reads the float at
  `+0x58` within the row following the table's eight-byte header.
  Original instruction tests cover all flag permutations with controlled
  multiplier and override inputs. Those tests do not establish the values
  stored in the loaded difficulty table.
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
| Rarity increase | `0xA38B94` can rerun the full lottery for eligible non-hell weapons, armor and accessories. It uses the stored seed and the source's low promotion flags. |
| Grace rewrite | `0x22812BC` and `0x228157C` can reach `0x22868B0` on upgrade paths, which writes the resolved grace to a selected slot. |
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

The following rows use the same class-3, area-zero, standard-lane witness
with rule `0xC1A5`. The comparison covers all seven physical positions,
including the stored group, effect, value, roll, category and generation bits.
The bounded comparison also tries every enabled same-class preference in
classes 3 and 4. See `HISTORICAL_ARCHIVE_GRACE_PROFILES.json` and
`HISTORICAL_PROFILE_REPLAY_BOUND_FLAGS.json`.

| Item | Seed | Exact bound promotion witness |
| --- | --- | --- |
| `0x4BF7` | `0x04BE` | Flags 0, seven of seven |
| `0x9C3C` | `0x1536` | Flags 0, seven of seven |
| `0x67F8` | `0x47A2` | Flags 0, seven of seven |
| `0xF523` | `0x86C4` | Flags 0, seven of seven |
| `0x5095` | `0xFBF4` | Flags 0, seven of seven |
| `0x1B0F` | `0xA8A9` | Flags 0, seven of seven |
| `0x9BB6` | `0x682F` | Pending. Best bound replay matches four positions. |
| `0xE61E` | `0x2A6B` | Flags 0, seven of seven |
| `0xE29B` | `0x6EAB` | Flags 3, seven of seven |
| `0x01A8` | `0xD974` | Flags 0, seven of seven |

For rarity-four ordinary gear, one promotion trial reads a 3% base. The
source bonus adds 10 percentage points and the class-3 factor doubles the
sum, giving a threshold of 2600 when flags 3 are set.
`0xE29B / 0x6EAB` draws 2433 from the matching sequence, so this bound source
replaces the earlier diagnostic forced threshold. The ordinary drop
path packs the two source bits in `0x54E728`, then passes them to the item
builder at `0x624CC4` through `0x626AF4`. The multiplier byte writer
`0x207C5C0` stores the byte before branching on the scroll-active input
passed by `0x54F864`. The capture leaves the historical enemy unbound.
`0x9BB6 / 0x682F` draws 8920. In that diagnostic context, forcing 8920 fails and forcing 8921
reproduces all seven positions. The higher threshold changes the RNG
sequence before several random effects and rolls. The ordinary blacksmith
pool rejects the stored star effect `0xF5D4`, and the direct grace rewrite
would leave the extra `0x80` marker where both captured grace slots retain
`0x02`.

`0x1114750` reads context `+0x0C` when the flag at `+0x08` contains
`0x04`. The direct-call census and the new original static pointer search
did not bind a producer of that bit and threshold for this record.
At `0x23DF991`, the immediate 10,000 is a random span. The subsequent
builder call at `0x23DFA00` receives twelve zero bytes. The bit 2 passed to
`0x9EBBBC` in `0x626AF4` belongs to the rarity-selection input. The
subsequent affix builder receives the separately packed low two bits.
These paths cannot serve as a forced promotion witness.
`AFFIX_ENTRY_STATIC_POINTERS.txt` scopes the null static pointer result to
decoded RIP-relative references and absolute data pointers. Dynamically
constructed pointers and unresolved later operations remain open.

## Product verdict and validation

The inventory audit requires a positive replay for a natural verdict. The
supported search includes the zero-context lottery and the three nonzero
combinations of source bonus and difficulty multiplier, for ordinary affixes
and the mode-3 conversion, plus eligible scroll grace in the ordinary drop
lane. The comparison covers group,
effect, stored value, roll, category and generation marker bits in all seven
physical positions. A compatible layout without a positive replay is pending.
The structural audit retains conflicts it can establish from the stored
record. Draft validation and explicitly modded transactions use their
existing entry points.

| Check | Result |
| --- | --- |
| Original seed fixture | All 900 original generator outcomes match byte for byte. Of those, 880 contain affixes and pass the product audit, and 20 are cleared outcomes. |
| Historical inventory | The production audit returns 101 natural and 9 pending across 110 retained records. |
| State model | TLC explores 193,071 distinct states. All 21 deliberate faults trigger their intended invariants. |
| Protected-save regression | An isolated encrypted save exercises a natural result, a seed-only change, a group-marker conflict and both historical threshold cases. The audits leave the encrypted save bytes unchanged. |

Repeatable receipts include `DIRECT_REFERENCES.txt`,
`LOTTERY_CONTEXT_WRITES_ASM.txt`, `WRITER_REFERENCES.txt`,
`NATIVE_SOUL_WRITERS.json`, and `INVENTORY_NATIVE_REPLAY_SCROLL_GRACE.json`.
The evidence directory's README lists commands and receipts, including
the encrypted-save re-read of the proven and unresolved historical cases
in `scroll-grace-encrypted-save-e2e.log`.

## Open evidence

`HISTORICAL_CONTEXT_GAPS_SCROLL_GRACE.json` records one row per historically pending item, including
the diagnostic context and what remains unbound when available.

- The remaining positive coverage needs source-specific area and preferred
  grace inputs, the relevant skill state, and predecessors for the later
  single-slot or append operations. The history is not reconstructible
  from progress and current affixes alone.
- Four additional hell records have seven-slot matches with a class-3
  `0xC1A5` rule and flag 0 in mode 3. The conversion gate at `0x309CD4` and
  scroll activation must be reachable together before those paths can
  produce a positive verdict. The conversion gate checks the first word of
  the active content manager. At `0x21A0E0C`, a row from manager `+0x188`
  links to a row from manager `+0x2F0`. The linked row's word at `+0x28`
  is the active binding installed by `0x219E618`. The conversion attempt
  also checks progress and source eligibility before it can enter mode 3.
  The installed content table (member 398) has one row with its scroll
  gate enabled, at row 129 with first DWORD `0x0928`. The area
  table (member 83) has 34 nonzero header values across 161 rows. The
  area initializer at `0x223C56F` reads the active scene word at
  `player+0x48 -> +0x110`. Another writer at `0x1C21DC8` resolves an
  encounter argument through the regional lookup. The scene or encounter
  value needed to bind the scroll mission to an eligible conversion area
  remains open. See `HISTORICAL_ARCHIVE_GRACE_ALL_GAPS.json`,
  `rea-scroll-hell-mission-callers/DECOMPILE-4.json` and the resource
  and instruction receipts in `rea-scroll-hell-manager-verified`.
- Four additional records carry fixed sets, so the grace lottery does not
  run. Sampling five classes, both runtime lanes, file-derived area keys
  and the native low promotion bits yields no exact match. The forced
  threshold diagnostic does reproduce them.
  See `HISTORICAL_FIXED_SET_PROMOTION_DIAGNOSTIC.json`.
- The producer of a forced promotion for `0x9BB6 / 0x682F` remains unresolved.
  Its diagnostic thresholds are outside the positive witness search.
- The source-state byte at `+0x367A` is consumed and cleared by `0x54E728`.
  `0x207C5C0` sets it with a set of entity modifiers, and `0x65A8A8` can
  copy it from an incoming state byte. In one confirmed caller, `0x54F864`
  invokes the setter for source metadata `+0xA0` bit `0x800` and a type
  class greater than two. The relationship between these
  callers and the player-reported Stone of Penance +7 remains unverified.
  See `DROP_SOURCE_BYTE_WRITERS.txt` for the decoded writes.
