# Status sources, timers and overlapping effects · PC 3.01.01

[Combat reference](combat-research.md) · [Clan comparison](clan-benefits-and-positive-effects.md) · [Medicine and regional progress](medicine-and-region-progress.md) · [Evidence index](combat-evidence.json)

## Does a second attack buff help?

There are two separate answers. In the measured branch, the earlier status multiplier takes one winner per status key. The later Kuroda count visits every active object that passes its positive classification. A losing object can still count. A new cast can also replace an old object before either calculation. A tooltip, a cast count and an icon row cannot distinguish these cases.

These traces use unscaled rows in archive 03 ordinal 90 under a neutral owner, with the progress inputs specified below. Keys here identify sources. They are not equipment effect IDs. The source and status namespaces overlap numerically.

| Operation | Remaining objects at update | Outgoing factor | Count | Explanation |
| --- | --- | ---: | ---: | --- |
| Apply `0x6F` | +10%, time 1,200 | 1.10 | 1 | Status `0x312` |
| Apply `0x30` while it remains active | +10% and +15%, times 1,200 and 600 | 1.15 | 2 | The stronger object supplies the factor |
| Advance the pair by 599 and then 1 | +10% at 600 and +15% at 0 | 1.15 | 2 | The pass applied its winner before decrementing the timer |
| Update with zero further elapsed time | +10% at 600 | 1.10 | 1 | The pre-pass removes the expired object |
| Advance 600 and update again | Empty | 1.00 | 0 | No active effects remain |

Both insertion orders give the same numbers. Durations here are internal coordinates. These probes do not convert them into real-time seconds. A replacement case starts with `0x6F`, advances by 100 and then inserts `0x31`. The remaining 1,100 units are replaced by 300. Both give +10%. Longer remaining time does not protect the old instance in this path.

## What the source key actually does

The reader at `0x25170C` resolves 477 unique u16 source keys at `+0x28` in 44-byte rows. Their `+0x2A` targets cover 245 distinct keys. All resolve to descriptors in ordinal 1275, 289 rows of 28 bytes, key `+0x14`. The descriptor label and description IDs are at `+0` and `+4`. The primary Simplified Chinese and English resources are archive 17 members 376 and 170. They supply 182 names and 204 descriptions. Exact lookups of the remaining keys in 571 and 70 add 68 names and 42 descriptions. All 250 nonzero name references and all 246 nonzero description references resolve in both languages. The 39 untitled rows have a zero title key. The atlas keeps resource IDs, labels and description hashes. The localized keys for 火 and 毒 use the second pair for names and the first for descriptions. See [periodic damage](periodic-damage-and-buildup.md).

`0x251108` obtains duration and magnitude from `+0x0C` and `+0`. The scaled variant uses the respective percentages at `+0x14` and `+8`. With descriptor bit 2 clear, the magnitude is multiplied by 0.001. `0x250DD4` and its cold fragment `0x1B3DF9A` can replace the inputs before construction. Other modes can use owner state. Neither the base magnitude nor a display string is a universal formula.

`0x2518C4` and `0x1B3E3CA` create 249 objects from the 289 descriptor keys under the recorded fixture. They use 122 different virtual tables and yield 116 distinct type results at slot `+0x28`. The other 40 calls returned null. Seven of those keys are targeted by rows in ordinal 90. Keep them unresolved for other routes. This test does not establish that those statuses are unavailable in play.

The construction sweep uses a local allocation arena. It follows actual class constructors, including virtual calls whose retained image addresses have been checked and relocated only in the emulated copy. Source setup, the status object factory, map insertion and the owner pass have separate receipts.

## Why a positive flag is insufficient

For each constructed type, invoke its own slot `+0x78` with incoming magnitude −0.10, 0 and +0.10. Then test `0x230CDFC` on the object, on its active and suppressed form, and on its inactive form. The neutral owner has zero special flags.

| Incoming amount | Classified positive out of 249 | Disagreements with that key's descriptor bit 3 |
| ---: | ---: | ---: |
| −0.10 | 186 | 49 |
| 0 | 214 | 17 |
| +0.10 | 209 | 2 |

Of the 249, 174 pass all three probes, 28 pass none and 47 change classification. These are test coordinates, including values a particular source might never supply. The counter also requires object `+0x14` bit 0. Toggling the suppression bit at `+0x15` does not veto that predicate.

- Damage modifiers `0x312`, `0x9F`, `0x17D` and `0x354` resolve to table `0x3DD2608`. `0x2312750` chooses the positive descriptor at a factor of exactly 1.00. Even a `0x9F` object at that boundary can pass. Three keys share the localized name 造成伤害增加. Only `0x312` has direct ordinal-90 references among those three.
- At `0x2312C78`, 昂神 (`0x139`) requires `object+0xA8` strictly above one. At `0x2313200`, the object for `0x3F4` reads the flags for `0x37E`. These are the two disagreements at the +0.10 input.
- 常暗 (`0x26E`) reads `[owner+0xE8]+0x80` and bit 1 of `[owner+0x3A0]+0x188`. Mode 1 passes. Modes 0 and 3 need that bit. Modes 2, 4 and 255 fail. All 24 combinations of six modes and four low-bit patterns were checked. The fixture does not identify which actors or encounters produce these values.

## Replacement, competition and applied value

1. **Insert.** `0x251F04` branches through virtual `+0x30`. The positive mode-zero path at `0x2526DA` requires equal key and equal virtual type. If the existing signed 16-bit tag at `+0xA0` is nonnegative, equality of that tag decides replacement. Otherwise both virtual strength `+0x50` and the float at `+0x28` must compare equal. These checks use the encoded float values. Source `+0x74` and duration do not participate in this equality. `0x252DE8` inserts into the ordered tree after any removals. Negative modes have separate handling.
2. **Select.** `0x210440` first prunes objects failing virtual `+0x20`. Within a run of equal keys, strictly greater virtual strength wins. The first object retains a tie among surviving objects. `0x355B70` sets `+0x15` bit 3 on the other objects. A suppressed object still loses time.
3. **Apply.** In `0x231024C` the strength for the attack class is the absolute distance of `+0xAC` from one, falling back to `+0xA8` if `+0xAC` is one. The selected object multiplies owner status block `H+0x80` by `+0xA8` via `0xB1F280`. Here `H = actor + 0x2DC0`. The mitigation class at `0x3BFBD88` uses `0x250DAC` with the cold fallback at `0x1B3DF8C`. `0x353EB0` multiplies `H+0x3C` and `H+0x40`. Each pass starts with neutral values in those fields.
4. **Extend.** `0x230D6C4` finds the first object by nonzero source `+0x74`. `0x2324344` checks that the source exists and the timer is still positive. A suppressed `0x6F` at 900/1,200 ignored a request for `0x31`, rose to 950/1,200 after +50, then 1,251/1,251 after +301. A large negative adjustment reached 0. A further positive adjustment could not revive it through this path.

In 192 controlled identity cases, 22 replaced an earlier object. Two applied amounts of +10% and +15% ordinarily give 1.15 and two counted objects. Giving the +10% object a distinct comparison amount of +20% makes it win at 1.10. Giving both a comparison amount of +20% causes replacement at equal `+0x28`. With different `+0x28`, both survive and the first wins the tie. These tag and comparison controls are synthetic.

The distinction also appears in the source reader. For source `0x3C1`, changing only `[owner+0xE8]+0x2A4` from 0 to 2.5 changes the applied factor from 1.15 to 1.175 while comparison stays at 1.15. The field is a test input here. The four mode-2 sources were checked at 0, 1, 2.5 and 10.

## Every ordered combination of the two source families

The input domain has 45 sources targeting `0x312` and 20 targeting `0x2D6`. The singles test uses both scale modes. The ordered grid includes self-pairs and both orders across keys, with scale mode off, zero owner contribution, no peer actor, maximum tested progression, neutral global rules and the default source tag. The incoming reader is executed through insertion, stopping before the global notification at `0x2523BB`. Storage allocation and release use a local arena. The ordered-tree search, insertion, rotations, removals, timing, suppression and coefficient updates execute the captured instructions. Node order, parent links, color constraints, black height, edge pointers and object liveness are checked after updates.

| Ordered input | Pairs | First replaced at insertion | Two counted | One counted | Zero counted |
| --- | ---: | ---: | ---: | ---: | ---: |
| Attack then attack | 2,025 | 269 | 1,592 | 425 | 8 |
| Mitigation then mitigation | 400 | 116 | 284 | 116 | 0 |
| One of each in either order | 1,800 | 0 | 1,720 | 80 | 0 |

Replacement is a separate event from the three outcome columns. In unscaled mode `0x35D` and `0x130` each create a +11% object at zero duration. Either can replace a live +11% object such as `0x1C8` before the next update removes the replacement. In contrast, `0x1B9` and `0x134` make neutral 1.00 objects that count under these defaults. Another applicator can override their input. This grid measures the implementation, not the probability of seeing a pair.

## What reaches damage

`0x69CBD8` reads `actor+0x2E40` from the earlier status pass. The local guard in R15B can suppress that factor. A separate adjacent term at `actor+0x2E5C` was held at one. `0x59C114` adds excess over 1 to the positive side or multiplies the reducing side. `0x69D05F` folds those pairs. Later, `0x69FF6E` checks packet `+0x289`. `0x69FFE9` counts for Kuroda, `0x6A0D17` incorporates the term into the equipment pairs and `0x6A1819` multiplies the two stages. These are linked instruction slices with neutral intervening contributions.

For a six-source stress case (`0x31, 0x30, 0x39, 0x2DF, 0xFF, 0x6A`), all six counted. Only the 1.35 strength applied to the earlier outgoing pool. Grade 11 supplied 10.4 points to the later pool. A neutral physical equipment input gave `1.35 × 1.104 = 1.4904`. A 1.20 elemental input gave `1.35 × 1.304 = 1.7604`. The full sweep covered 256 cases including the entry guard, suppressed factor, absent grade and fixed set grades. The constructed list does not establish a playable six-source rotation.

## Verification files

The local evidence pack contains `status-construction.json`, `status-atlas.json`, `status-pairs.json` and `status-history.json`. The linked [compact evidence](combat-evidence.json) includes sample traces. For generalization, separately identify actual item or skill triggers, timing, peer or enemy state, conditional effects and the final hit. No assertion here requires a live process, edited save or optimizer build.
