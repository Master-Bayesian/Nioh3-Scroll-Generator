# Can Versatility and Versatile Core coexist? · PC 3.01.01

**Yes, in a single eleven-slot stat build.** Five pieces of The Rightful Eccentric with Set Bonus+ and six Susano markers suffice when the required count is reduced by one. Dropping only the scroll's grace kept the stacks but reduced the next controlled hit after nine distinct events from **1,930 to 1,609**. Removing the plus flag on just one of the five armor pieces stopped the damage stacks altogether. The flag-removal case is an artificial negative control. A second way to enable them is the [selected passive](passive-skills-and-mystic-dyad.md). The [book reference](skill-book-rewards.md) identifies a place to test this option.

[Research index](combat-research.md) · [Set counting](equipment-group-and-set-pipeline.md) · [Hit order](versatility-and-hit-order.md) · [Evidence](combat-evidence.json)

**For a stronger equipment check**, see [the two NG4 builds with a direct rarity-4 scroll](ng4-equipped-loadouts.md). They use different generated lines and pass the offline equipment validator. Keep the numbers below with the original painting projection.

## The constraint

| Grant | Tier | Actual pieces with one reduction | Why it matters |
| --- | ---: | ---: | --- |
| 横行天下的倾奇者 · `6982` | 6+ | 5 plus pieces | Adds `8235` at raw 80. Removing the plus flag on even one of these five loses this tier. |
| 二天一流 · `00F8` | 7 | 6 | Also grants `8235`. Six fixed markers and six Susano markers would require 12 separate slots in this layout. |
| 素盏呜尊的恩宠 · `CE68` | 7 | 6 | Grants `E2CD` at raw 200. Without an enabled damage history this has no effect in these contacts. |

The selected style has two melee slots, one ranged slot, five armor slots, two accessories and one scroll in this test. The reduction comes from `53D4` on `4987` (八尺琼勾玉), submitted as group `38BA` with value 1. The accessory also has its own grace. A different reduction source or an extra passive changes the construction problem. The 12-slot observation concerns these particular simultaneous set sources.

## Current generation witnesses

This check uses the installed PC 3.01.01 tables and the protected crate's offline equipment generator. There is no inventory read. Each of 33 templates was checked against every 16-bit seed under two difficulty indices, giving 4,325,376 trials. Both profiles use level 200, +30, rarity field 5, mode mask 1, ordinary reward, zero flags and progress fields 9999. The projection below uses **difficulty index 3**. A matching seed witnesses an independent request. Counts are neither enemy drop rates nor proof of an in-game route through all requests.

| Slots | Templates in order | Witness seeds | Matches per 65,536 |
| --- | --- | --- | ---: |
| 0, 1 | `4BF7` Bizen Tachi, `4167` Mino dual swords | 23077, 8813 | 3,972 |
| 4 through 8 | `EFED DEF2 9615 8454 9F56` | 52072 each | 65,536 |
| 9, 10 | `4987` Yasakani Magatama, `2B98` Omamori | 8813 each | 3,972 |
| 13 | `CC31` Longbow | 8813 | 3,972 |
| 15 | `E604` level 180, modeled as painted rarity 4 | 4707 | Separate preview |

Three training templates (`9F24 F49C F68C`) returned 65,536 empty outcomes each for this request. `72DE`, which has its own fixed set, returned nonempty results with no matching grace. This distinction matters. A template that works in a stat fixture can fail the generation test.

The scroll case is conditional. Both preview revisions, playthrough 3, reported `CE68` for seed 4707 and no grace for the separate 128959 control. Mode 1 with the chosen preservation threshold and no alternate preference supplies the prediction. The projection retains the four original lines and replaces the placeholder with the predicted, normalized `CE68` (group `A953`, value 0). It ignores final slot sorting. See [painting and rarity](../pc-v3.00.01/scroll-painting-and-rarity.md) and [preference and lifecycle limits](../pc-v3.00.02/double-grace-and-lifecycle-audit.md). The worker only supplies a complete next preview for a different transition. A completed rarity-3 to rarity-4 painting operation for this seed has **not** been observed on this build.

## What changed on the same contact?

The full projections preserve generated effect IDs, raw values and the relevant armor flag. A separate minimal projection preserves just the two set sources and the reduction. Both use the original `0x317030` stat builder and subsequent event and hit code. Attributed values are `[100,25,50,200,130,25,82]` in table order. The hit is a controlled 26/14 mixed contact. Each row below fixes the active hand and input while independent events accumulate.

| Full projection | Input | Zero | One | Nine |
| --- | ---: | ---: | ---: | ---: |
| Sword held | 2,695 | 1,133 | 1,417 | 1,930 |
| Same, omit scroll grace only | 2,695 | 1,133 | 1,180 | 1,609 |
| Same, lose one armor marker, its plus flag or the reduction | 2,695 | 1,133 | 1,133 | 1,133 |
| Dual swords held | 2,729 | 1,132 | 1,415 | 1,929 |
| Dual swords, omit scroll grace only | 2,729 | 1,132 | 1,179 | 1,607 |

`generation-candidates.json` retains request parameters, seed counts, digests and witnesses. `coexistence.json` binds that file by SHA-256 and records 72 projections, 720 hit observations and 16 separate slot controls. The event keys are stimuli for testing history. They do not establish a playable nine-art route with either weapon. The test also makes no claim about roll preferences, inventory markers or character ownership.
