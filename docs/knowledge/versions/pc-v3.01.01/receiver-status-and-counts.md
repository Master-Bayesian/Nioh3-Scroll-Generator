# Why three debuffs need not mean three counted elements

PC 3.01.01 · [Combat reference](combat-research.md) · [Current resources](current-hp-and-ki.md) · [Receiver profiles](receiver-scenarios.md) · [Evidence](combat-evidence.json)

**Three quantities are independent.** Damage received is modified by the receiver's status objects. Water-specific attack checks a live status key. Western Painter's Resolve counts selected active ailment records. A single generic debuff counter loses all three distinctions.

## Visible-status controls

`target_status.py` uses a separate receiver entity, stats, bank, status tree and presentation references. `580A20` constructs default parameters. `251108` applies sources to the receiver and `1877D8 → 210440` rebuilds the status fields. Contact damage comes from the original attack and hit paths. This experiment tests a supplied snapshot. The caster and actor levels are fixed. It does not simulate the accumulation required to create that snapshot.

| Status objects on target | Physical scalar | Elemental scalar | Katana | Ninja quick | Ninja Water Sword, Water |
| --- | ---: | ---: | ---: | ---: | ---: |
| Clear | 1 | 1 | 681 | 493 | 395 |
| Saturation | 1.2 | 1 | 796 | 573 | 415 |
| Confusion alone | 1.4 | 1.4 | 954 | 691 | 554 |
| Reduced defense alone | 1.2 | 1.2 | 817 | 592 | 474 |
| Saturation and Confusion | 1.68 | 1.4 | 1,115 | 803 | 583 |
| All three | 2.016 | 1.68 | 1,337 | 964 | 699 |
| All three, Confusion operand 1 or 2 | 2.448 | 2.04 | 1,624 | 1,171 | 849 |

- The sources and classes are `37A → 22F`, `4C → 2E9` and `3DF → 347`. The default Confusion operand at object `+AC` is zero. Controls explicitly set 1 and 2. The effect on `H+D0` is 0.5 for the tested receiver. The damage channels are at `H+3C` and `H+40`. Retain single precision and truncate the actual channel results.
- The effect tree is ordered. Reversing installation produces identical damage. Rebuilding a clear receiver after all three restores the initial hit. Existing presentation keys are supplied to avoid creating external effects. Two independent weapon controls repeat the same comparison.
- The legacy preset also wrote `owner+3110`. At `69B519`, `RDI` is the attacker and `R13` the receiver in these tests. A read monitor sees no reads from the receiver at `+3110..+3117` during these hits. Perturbing the receiver's old field to 1 and 3 leaves them unchanged. This says nothing about other branches or the attacker's related fields.

## Equipment interventions

The two generated families below use different weapons. Each comparison clears only its own earned field on the same character to measure its contribution.

**Owatatsumi.** Seven effective pieces of `47EC` grant `AE4B`. At raw 350 the generated owner stores about 0.35 at bank `+358`. `69D83C..69D85A` tests an active `22F` status through `69A0AC`. With the target saturated, this owner scores 978 against 746 with only the bank contribution removed. Without that status it scores 622 in both cases, even when the experiment marks the water channel active. An additional 0.35 in the conditional multiplier does not guarantee exactly 35% more final damage.

**Western Painter's Resolve.** The seven fixed ninja pieces of `C279` grant `E71C`, enabling bank `+BC8`. After the separate local action gate at `69D8F7`, the hit calls `1CB70F8` on the receiver's `+34D0` collection. Count only records with state 1 and a nonzero byte at `+5C`. The counter ignores status tree size, the old mask and mere partial buildup. There is no added factor for zero.

| Counted active channels | Curve `0329` added fraction | Same three status objects, first water contact |
| ---: | ---: | ---: |
| 0 | 0 | 721 |
| 1 | 0.20 | 856 |
| 2 | 0.28 | 910 |
| 3 | 0.36 | 964 |
| 4 | 0.42 | 1,004 |

`254C78` initializes the count bit only for types 0, 1, 2 and 22, linked to `39`, `22F`, `226` and `F9`. The ordinary 21-position construction contains 17 distinct defined types and four reserved positions. Each of the four qualifying types occurs once. Confusion (9) and poison (3) both have a clear bit. The defense reduction status supplies no additional eligible record. The remaining curve rows through 0.60 at seven exceed this ordinary layout. In particular a real Confusion event may imply multiple elemental records. A preset that names only Confusion must specify the supporting elements or present a range.

## Limits and rerun

`ailment_records.py` executes the constructor, native field-initialization blocks, channel lookup and counter with externally supplied storage and list links. The 256 counter controls include four record states. `combat_sets.py` validates the generated equipment. `target_bonus.py` crosses four object configurations with eight independent active-channel selections on each owner, then repeats with the eligible bank field cleared. These 128 controls deliberately include inconsistent states to isolate causation. They do not imply a legal order for producing every state. Defense, life, resistance and action flags remain scenario inputs.
