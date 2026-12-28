# Neutral contact controls for all 144 selectors · PC 3.01.01

[Selector inventory](optimizer-scene-index.md) · [Ki schedule](skill-ki-cost.md) · [Local projectiles](local-projectile-contacts.md) · [Spirit Force](spirit-force-ignition.md) · [Evidence](combat-evidence.json)

**Every selector now has a neutral damage control on an identified primary weapon.** A selector that requests a peak or a particular element retains that request in the index. Its neutral control measures the underlying move before applying those conditions. It cannot certify a peak score.

## The join

`selector_controls.py` maintains exactly one equipment digest, weapon ID and rebuilt attack per school and weapon class. The 15 distinct primary-weapon cases use the same allocation and fixed synthetic receiver. For 117 fixed selectors, it requires all 171 contacts in their original order. Of these, 155 take the local actor path. The five projectile families cover the other 16 by linking the template ID, hit key and unmodified projectile replay. A zero-damage contact is kept. Physical and elemental channels must sum to the reported total on each hit.

All 16 samurai Water Sword selectors share the same 20 template links. Nine request the opening three actions, which give 6 contacts for 1,687 in this control. Seven request the paid sequence, which gives 44 contacts for 12,627. Each uses the actual main hand in the first melee position, with the continuation learned, no armor and no added attack status. An immediate repeat of the full sequence after the shorter one must reproduce all inputs, costs and contacts. The different inventories in [the two-weapon comparison](water-sword-loadouts.md) give different totals.

## Eleven other paid routes

| Route | Ki debits | Full contacts | Total at 1,149 Ki | Contacts starting at 1 Ki | Total at 1 Ki |
| --- | ---: | ---: | ---: | ---: | ---: |
| Reaper | 14 | 14 | 6,470 | 1 | 390 |
| Ninja Water Sword | 24 | 44 | 7,433 | 4 | 1,193 |
| Ninja Water Sword, Water | 24 | 44 | 6,202 | 4 | 1,268 |
| Switchglaive Moushin | 30 | 12 | 7,260 | 2 | 1,210 |
| Gouatsu | 283 | 10 | 2,996 | 1 | 728 |
| Mad Spinner | 257 | 11 | 14,348 | 2 | 2,863 |
| Mad Spinner, Wind | 257 | 11 | 14,237 | 2 | 3,024 |
| Ranretsu | 381 | 30 | 7,886 | 2 | 662 |
| Ranretsu, Ren | 400 | 50 | 10,175 | 2 | 599 |
| Uzushio | 50 | 13 | 4,794 | 5 | 1,794 |
| Soryu | 7 | 15 | 6,846 | 4 | 1,698 |

A Ki debit, action and contact are different units. A low starting balance can still admit a finisher. Uzushio begins with slots 2, 2, 3. Soryu visits 5, 2, 11 after its opener. Sorting or deduplicating those slots changes the sequence.

## Evidence and assumptions

- `sustain_refs.py` pins eleven old trace identities. With their clock assumptions and profile, `sustain_runs.py` reproduces 2,031 historical balance samples bit-for-bit using current action data and bounded native payment. This is a compatibility experiment. The table uses a fresh current profile.
- `held_routes.py` checks the supplied command and the native primary exit at the scheduled time. `held_commit.py` extends the selected edge into the dispatch record. The harness provides the clock, action-end condition and admitted input. It does not drive the external scheduler.
- `held_scores.py` rebuilds the weapon and body for each route, executes Ki payments and calls the current contact path for each designated slot. It scores once before the incoming phase payments and once after them. Both placements preserve the 254 full-start contacts and their totals on these neutral controls. A reverse-order replay checks stale state. A build that scales from remaining Ki may separate the two placements.
- Full-start totals are single-precision sums of ordered contact totals. They omit encounter-time limits, movement, body collision, post-contact target resource changes and additional event bonuses. Use [receiver replay](receiver-scenarios.md) when the current HP or Ki matters.
