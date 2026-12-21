# Scroll Paths in PC v3.00.02

A Path trades a benefit for a penalty. The numbers below come from game tables and code, with worked examples rather than measured hits. The Chinese labels identify the in-game effects. Co-author Saber_Li wrote the original guide.

| Path | Benefit | Cost |
| --- | --- | --- |
| 地狱道 · Demon | Longer buffs | Longer debuffs with removal restrictions. The two duration factors are 1.40 and 1.30. Their assignment still needs a timed test. |
| 饿鬼道 · Ravenous | Add 50 life per eligible Amrita absorption event before further healing modifiers | Amrita gauge gain ×0.80, truncated to an integer |
| 畜生道 · Beast | Add 30% Guardian Spirit Skill damage and 20% Guardian Spirit Skill Ki damage to their respective bonuses | Spirit Force cost ×1.30 before reductions |
| 修罗道 · Ruthless | Add 20% melee damage. Multiply Ki recovery speed by 1.20 | Add 30% to damage taken |
| 人道 · Avaricious | Add 60% to the general item drop rate bonus | Lose half the computed reference life, rounded down |
| 天道 · Gods | Add 45% to Ki Pulse recovery | Ki recovery speed ×0.75 |
| 欲界 · Steered to Desire | Add 50% each to gold and Amrita earned | Medicine healing ×0.50 |
| 色界 · Steered to Form | Add 30% to status accumulation inflicted | Add 15% each to Ki damage taken and incoming status accumulation |
| 无色界 · Steered to Formlessness | Guard and dodge Ki cost each ×0.85. Guarded elemental damage ×0.71 at the guard step | Add 25% each to damage taken and Ki damage taken |

## What changes on an existing build?

**Melee.** With 60% applicable melee and stance bonuses, Ruthless changes the multiplier from 1.60 to 1.80. A hit worth 1,600 becomes 1,800 if other factors stay fixed, a 12.5% gain. The Ki recovery multiplier still gives 20% at its step. With 40% damage reduction and no other increased damage taken, an incoming hit worth 600 becomes 780.

**Guardian Spirit Skills.** With 50% skill damage already, Beast raises damage by 1.80 / 1.50 − 1 = 20%. With 30% cost reduction, the skill costs 1.30 × 0.70 = 91% of base, up from 70% before equipping Beast.

**Farming.** With 40% general drop bonus, Avaricious changes that factor from 1.40 to 2.00. A 10% base chance becomes 20% instead of 14% if no other factors apply. Equipment-specific bonuses use a separate factor. If reference life is 4,000 and life before the deduction is 6,000, the deduction leaves 4,000 at this step.

**Guarding.** Formlessness converts 60 points to 29% reduction. Ordinary guard reduction applies separately. For 1,000 elemental damage after ordinary guard reduction, the extra guard step alone leaves 710. In a comparison that also includes the upstream 25% damage penalty, the estimate becomes 887.5 instead of 1,000, or **11.25% less damage**. This assumes no other increased damage taken, no caps and no rounding. Unguarded hits get no such guard benefit. Whether the Ki damage penalty and guard cost reduction both affect a given block remains open.

## Can I roll a specific Path?

Ordinary Calamity (D523) generation requests the nine-Path special group in Slot 2. All nine have equal base weights in the same four columns. Generation context can change eligibility. Authored records and rerolls have separate rules. Neither 1/9 nor 1/6 is an established per-scroll probability.

See the [technical notes](scroll-paths.md) for the IDs, calculation order and checks still needed.
