# PC 3.01.01 | A finite inventory with different best choices

**Choosing the strongest opening loses 2,743 damage over the paid Water Sword route.** Even with identical weapon attack, the best armor for a quick katana hit loses to a different set for strong attack. These are reproducible ranking tests on one synthetic bag.

[Combat index](combat-research.md) · [Profile fields](snapshot-fields.md) · [Eleven positions](ng4-equipped-loadouts.md) · [Paid route](water-sword-loadouts.md) · [Evidence](combat-evidence.json)

[Reference inputs](../../../../test_fixtures/pc30101_combat/optimizer-inputs.csv) · [Expected hits](../../../../test_fixtures/pc30101_combat/optimizer-answers.csv) · [Standalone checks](../../../../research/pc30101_combat/README.md)

## What is fixed

- The bag contains 26 distinct records with unique identities. Each armor position chooses between the two [generated witnesses](ng4-equipped-loadouts.md). From helmet through feet, bits 0 through 4 of the mask pick Atago when set and Eccentric otherwise. Only armor changes. The second page keeps a different physical bow of the same template.
- [Two Yang slots](soul-core-contributions.md) take an ordered pair from `EB60`, `D0F4`, `9443`. The individual attack and defense pairs are (271,257), (261,267) and (264,262). In that order, indices 0 to 5 refer to AB, AC, BA, BC, CA, CB. Six occupied Yin slots (`B3B0 2350 6E53 53DE 1689 F4F8`) remain fixed. Reversing a Yang pair changes the projection and can change the order of prepared spells. All numerical ties below preserve both physical choices.
- Stage 4, initial guardian 3 and level 577 allow the [two complete reset vectors](allocation-budgets.md) below. Both spend 612 attribute points in the order 体, 心, 刚, 武, 技, 智, 咒. No extra allocations. Passive `8781` enabled. Guardians 3 at level 50 and 465 at level 25, main slot 0 and threshold 22. These guardian and skill inputs are controlled externally.
- Each duration test starts with full Ki, paid actions, the upgrade enabled, an empty Arts gauge and a constant receiver. All submitted hits connect. No Ki recovery, interruption, lethal stop or enemy depletion. Compare [target sensitivity](receiver-scenarios.md) before applying a result to a particular fight.

## One choice wins the opening, another wins the route

Both rows hold mask 31 with pair 1 or 4, at 5,274 HP and 4,694 defense. Dual swords are active.

| Allocation | Attributes | Attack | Ki | Hits | First | First six | Total |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 142, 25, 50, 200, 130, 25, 40 | 3,322 | 1,149 | 48 | 891 | 4,345 | 38,230 |
| 1 | 142, 55, 50, 170, 130, 25, 40 | 3,295 | 1,247 | 52 | 882 | 4,301 | 40,973 |

The extra four contacts outweigh the loss per hit. There are 64 ties for the highest panel attack and only two for the best total. The neutral guardian control produces the same reversal, from 37,277 to 39,938. Its omitted guardian inputs are an isolation control.

| Minimum defense | Eligible | Best total | Allocation, mask, pair |
| ---: | ---: | ---: | --- |
| 4,672 | 384 | 40,973 | 1, 31, 1 or 4 |
| 4,695 | 188 | 40,919 | 1, 31, 0 or 2 |
| 4,700 | 128 | 40,814 | 1, 31, 3 or 5 |
| 4,710 | 4 | 30,193 | 1, 1, 3 or 5 |
| 4,711 | 0 | No result | Keep the user's constraint |

The record includes the intermediate breakpoints. Setting only an HP floor of 5,200 keeps 372 of 384 with the selected guardians and none in the neutral control. A separate check combining the maximum observed HP and defense is infeasible even though the two constraints are individually attainable.

## A three-move katana comparison

Switch to the first weapon. Hold allocation 0 and pair 1 constant. These are three separate one-contact starts. All three rows have **3,307** attack.

| Armor mask | Sword Ki | Quick | Strong | Winner |
| ---: | ---: | ---: | ---: | --- |
| 0 | 1,096 | 1,254 | 2,316 | Strong |
| 27 | 1,303 | 1,386 | 2,123 | Sword Ki and this weighted comparison |
| 31 | 1,214 | 1,411 | 1,966 | Quick |

The illustrative weights 45, 35 and 20 give mask 27 a weighted sum of **149,605**, or 1,496.05 per 100 weight units. Do not divide each column by its own maximum. The three requests were specified for this experiment. The default scene picker was not invoked.

The historical comparison takes up to 128 choices from each positive-weight column, deduplicates identical choices, requires scores for every declared column, then sorts on the weighted sum. For this exercise we break column ties deterministically by allocation, mask and pair. Among all 384 identities the three columns yield 132 distinct score vectors. The 45/35/20 union contains 250 choices. Across all **5,151** nonnegative integer weight triples summing to 100 the union retained every best tie. All winners were masks 0, 27 or 31.

A constructed control shows why this cannot certify another inventory. Give 128 choices each the vectors (100,1,1) and (1,100,1). Add one choice scoring (90,90,1). At 60/40/0 the 257th choice scores 9,000 and misses both shortlists. The best shortlisted score is 6,040. A separate choice missing its zero-weight column is also rejected. Report a proved finite optimum only when the full eligible set was covered or an independent admissible bound applies.

## Checks and limits

1. `owned-inventory.rs` exercises the current editor against a synthetic in-memory fixture with both revision fields set to `03010001`. Each result reads back its 20 selected physical rows. Duplicate occupied Yin, a Magic shortfall and stale identity are negative controls. [Native selector comparison](snapshot-fields.md) verifies all 384 projections.
2. `stock_scores.py` rechecks the chosen bytes, prepared spell keys and stat rebuild before each route. The control and selected rosters supply 18,768 scored hits each. `ranking.py` separately checks membership, constraints, permutations, ordered totals, ties and enumeration order. See `inventory_ranking`.
3. `overall.py` rebuilds each katana input for each attack, supplying 1,152 contacts. `compare_stock.py` checks the complete weight grid, ties and the numeric counterexample. See `three_objectives`.

The domain is 32 armor combinations × six ordered pairs × two allocations. It has no other item, guardian or attribute choices. The result does not certify the best build in the game, a complete save import, a desktop optimizer run or a live fight.
