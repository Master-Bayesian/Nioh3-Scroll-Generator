# Two flat attack lines and two family systems · PC 3.01.01

Two weapons can reach the same 2,818 on the selected attack and produce different results on a kick. The item collector, stowed slot and final record choice explain the difference.

[Research index](combat-research.md) · [Input selection](attack-inputs-and-style.md) · [Real motion rows](which-attacks-scale.md) · [Evidence](combat-evidence.json)

## Attack and Base Attack

Use the current archive-03 member 901 effect-to-group mapping. Run the full stat builder with a single synthetic affix on an otherwise identical item. Then use the original attack and hit routines with the same controlled front contact, style 1, held 39D9, six source statuses and actor `+20/+24 = 1/0`. Raw +148 tests a mechanism. These fixtures make no claim that +148 is a legal roll on this item.

| Line | Group | First record base | Third field, all six records | Ordinary input | Ordinary HP | Bit 59 input |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| None | — | 2,670 | 0 | 2,670 | 539 | 2,542 |
| Attack (攻击力), 53BC | 6A7C | 2,670 | +148 | 2,818 | 649 | 2,542 |
| Base Attack (攻击性能), 1DD4 | 8459 | 2,818 | 0 | 2,818 | 649 | 2,542 |

All seven Attack aliases (`53BC, 5222, CE36, 86D0, 7E06, D9C0, 384A`) and three Base Attack aliases (`1DD4, 7386, 9055`) were tested at 1 and 148 on both styles, plus two controls. A further 32 cases move each representative between held and stowed weapons. When the Attack source is stowed the six additions disappear. A stowed Base Attack source still changes its own pair at record offsets `+24/+28` relative to the stat root, leaving the other weapon's ordinary input intact.

A direct call to `0x6FDB28` with either group can add to all six third fields at `+2C + 64×i`. That experiment alone misses the earlier item-level handling of Base Attack. A stat builder must test the collector and dispatcher together. The [Cyclone Kick test](which-attacks-scale.md) supplies a real motion counterexample.

## What the group write census covers

The earlier narrow survey saw writes in 964 of 1,260 groups. Repeat each group with raw 1 and 200 on two populated styles, restoring every changed byte before the next probe. Across 5,040 dispatches, 1,020 distinct groups wrote into observed regions, 966 in the effect bank and 54 in the stat block. This adds 56 groups to the first pass. A write of an unchanged value still counts. The 240 without an observed write in these fixtures include conditional paths. For example, Crimson Zephyr needs five flagged pieces. Silence in a test is poor evidence for deleting a group.

An independent sweep uses 643 weapon definitions plus the empty sentinel, reversed in the second slot, for 12,880 dispatcher checks and 120 extra flag controls. The following rules concern dispatcher writes. A changed record may not be chosen for the hit.

| Group | Write observed at raw 37 |
| --- | --- |
| F919 / 052D | Both melee records in style 0 / 1 respectively |
| 8C47 | Records 0 and 1 independently when byte `+3D` relative to that record's first field is clear |
| 8703 | Record 4 when its corresponding byte is clear and its base is nonzero |
| 14 flat category groups | The melee record(s) whose individual item category matches, including a stowed match |
| 6A7C / 8459, dispatcher only | All six, subject to the earlier collector distinction |

The 14 flat categories compare member 329 `+20` with each weapon's `+58` via `0x3026F4`. In the first slot, 98 out of 644 inputs lack a match. Those are 28 with token `1302`, 22 with `33C9`, 47 with zero (including 42 ranged), and the empty sentinel returning `3C2E`. This is a limit of this particular vector of 14 groups.

## Enhanced Attack & Defense

A different path checks the **held** category through `0x301894`. This vector includes `B93B → 1302` and `94E2 → 33C9` for 16 categories in all. The 960 matches and 960 mismatches use both held positions and nonzero prior pools. Within grades 0–14, member 1333 keys `1DF9` and `874A` both yield `5.0 + 0.3 × grade` percentage points. The results are deposited independently at bank `+118` and `+11C`.

With grade 6, the two cells each gain approximately 0.068. A 112-contact grid varies style, grade, both gates and the presence of a supplied defensive value on the target. The following style-1 result uses an otherwise empty pair of cells. The source is checked near `0x69D124` through packet `+289` and the target near `0x6A2AFB` through `+288`.

| Active side | Raw physical before truncation | Physical HP |
| --- | ---: | ---: |
| Neither | 539.7503 | 539 |
| Source only | 576.4532 | 576 |
| Target only | 503.0472 | 503 |
| Both | 537.2544 | 537 |

A matched source and a matched target leave `1.068 × 0.932 = 0.995376` in this isolated case. The apparent two-point loss is reproducible. Contributions to an existing pool need that pool's starting value. The target amount here is copied from the computed defensive cell to isolate its consumer. No live target build, family eligibility or equal-level duel is inferred.
