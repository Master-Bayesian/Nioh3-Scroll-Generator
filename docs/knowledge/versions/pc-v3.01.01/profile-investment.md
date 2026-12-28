# Which account bonuses change an optimizer score?

PC 3.01.01 · [Combat reference](combat-research.md) · [Player fields](snapshot-fields.md) · [World progress](world-progress.md) · [Finite inventory](finite-loadouts.md) · [Evidence](combat-evidence.json)

**Spending the last bloodstone did not reduce the earned bonus.** The paid route reached 43,118 with either 9,925 left or zero left. The same equipment with a zero earned counter reached 40,973. Another source, the title that modifies skill damage, raised that control to 42,580. A solver that reads only the current balance or only the weapon panel will miss both effects.

## One controlled route

All 15 cases hold the same 20 physical references, mask 31, allocation 1 and Yang pair 1. Each starts at full life with 1,247 Ki and completes 52 accepted physical contacts. The target does not die. The comparison excludes buildup, new status commands and regeneration. Equality below means identical per-contact damage when verified by the control, without a claim of identical Ki expenditure.

| Supplied account state | Scored attack | Defense | Route damage |
| --- | ---: | ---: | ---: |
| Zero earned tiers, no purchases | 3,295 | 4,694 | 40,973 |
| Six filled purchase rows alone | 3,295 | 4,694 | 40,973 |
| 100 tiers alone, spent balance, or 100 tiers and six purchases | 3,445 | 4,844 | 43,118 |
| Full-life melee title alone | 3,295 | 4,694 | 41,943 |
| Equipment-weight title alone | 3,295 | 4,694 | 41,974 |
| Skill damage title alone | 3,295 | 4,694 | 42,580 |
| All title rows at their individual caps | 3,295 | 4,694 | 44,552 |
| All title rows plus both bloodstone sources | 3,445 | 4,844 | 46,910 |

Use the simultaneous rows as controlled contributions. Natural ownership and the time needed to earn these points are separate questions. For optimization, freeze the supplied character's earned resources. A build cannot independently increase the earned count, change a title's category or claim an unowned unlock.

## Two bloodstone paths

The [version profile](README.md) calls this currency Shura Jade. Use the earned counter and the spending fields independently.

The original writer at `1139C14..1139D22` projects ten 12-byte input slots from player `O+5E30` into tag `FB55CEF0`. The three nested tags `388F86A2`, `1274AC5C` and `C8482764` hold the row key, rank and recorded spend. The following four words starting at `O+5E70` use `D0B555FA`, `85C4FDB4`, `62918096` and `23F034B1`. Retain the second word separately. There is no need to infer its UI purpose.

* `1E49780` uses the first word, merchant spend in the fourth word and recorded purchase spend. In the bounded range the result is max(0, first − merchant − purchased).
* `319181..319261` follows the six `+B60` rows in archive 03 member 243. `A73CF8` obtains rank, `A790B0` reads the selected value. `1E49B10` sums successive prices from zero to rank inclusive. The maximal prices in archive order are 2,880, 185, 4,085, 715, 320 and 775. The sum is 8,960. The six lines concern drops, replenishment or currency. A greater purchase total alone adds no direct attack here.
* The same collector compares the **third** word `O+5E78` with every threshold in `+B68`, member 990. Match at equality. All 100 thresholds match the current editor contract. Entry one adds 3 to `6A7C` (attack), entry two adds 3 to `4BB6` (defense), then the groups alternate. At 9,999 or above both reach +150 in the tested range. The separate attack term leaves the weapon's 3,295 unchanged.

`boon_source.py` checks 95 rank rows, 300 threshold neighbors and 24 paired controls. The absent-row control writes an empty array, then initializes six zero nodes before lookup. The executable's dynamic map insertion on missing keys is outside this fixture. Artificial counter combinations isolate the inputs and do not describe a progression route.

## Title ranks and cost

`O+5ED8` is the category map, serialized under `60DEA549` with 60 slots. Its four 32-bit fields are category, level, prestige and points earned. `O+5F18` is the separate title map under `5B7B8239` with 200 slots. The title key is 16-bit, followed by a flag, rank and recorded expenditure at record offsets 4, 8 and 12. The independent lookup routines are `2402A30`, `3F1910` and `3F18D0`.

The nine category keys come from member 632. Member 782 has 36 rows of 272 bytes. Fields `+80`, `+84`, `+88` and `+8C` give title key, category, contribution group and rank limit. For each positive rank the collector `3193AD..31941E` reads the word at `4 + 4 × rank` through `A41454`. Missing and zero ranks contribute nothing. This matters for `3CE3`, whose zero column is nonzero.

**Do not infer caps from populated columns.** Four titles in category `A26F` stop at rank 5. Each still has nonzero parameters through rank 9. For example, `462B` has raw values 50 at rank 5 and 150 at rank 6. The collector can read the latter from a supplied out-of-range rank. The menu checks the cap at `24B1F85..24B1F97` and `3F168C` returns zero for the price of an over-cap request. Reject such candidates before price comparison. Zero is not permission to buy a higher rank.

`3F1700` reads the marginal price at `94 + 4 × rank`. Sum from zero through the requested rank. Four titles use cumulative costs 0, 80, 170, 270, 380, 500. The other 32 have nine upgrades. Each of the nine categories totals 2,000 at all four individual caps. `3F1418` subtracts the recorded spend returned by `3F1770` from earned points. Use a signed validation step so a deficit cannot wrap into a huge budget. Changing the spend field leaves the combat groups at a given rank unchanged. Preserve a supplied inconsistency for review. A hypothetical redistribution must also honor the stored eligibility and progression gates.

`title_source.py` compares all 36 lookups at ranks 0 through 31, 36 single-row contrasts and eight controls. `title_budget.py` checks 344 valid price cells, 36 over-cap requests and five category profiles. `progress_replay.py` verifies 780 contacts. The `account_sources` section includes field bindings, paid controls and hashes for the private source records.

## A separate mode

At `319067` a nonzero session selector `+3026` bypasses the first regional reward block. At `31941E` it enables a separate path. `1E3431C` reads up to five ordered nodes. A missing node stops the loop. `2400588` checks the profile byte at `7E + 19 × index`. Each enabled node supplies two 16-bit keys at `+38/+3A`. For each resolved key in `+B38` (member 172, 42 rows of 52 bytes), submit nonzero groups `+2A/+2C` with their words at `+08/+0C`. Nine rows have two groups. `session_source.py` checks 84 single-key cases, 192 style, mode and mask combinations and seven lengths.

A nonzero selector is a gate here. Its numeric identity matters upstream. Presets and weighted selection can supply different keys. Preserve the resolved ordered pairs when available. An ordinary profile gets no automatic bonus from this table. Do not treat the powerset of all keys as an attainable loadout. The controlled tests do not infer the player's current mode, seed, unlocks or random outcomes.
