# PC v3.00.02 Soul Core Two-Star Static RE (`FB-08`)

This note records the read-only static reverse-engineering check on **PC v3.00.02 (`FILEVERSION 3.0.2.0`)** for whether a Rarity 5 / Depths Soul Core (such as `祟枭的魂核`) can legally acquire **two starred affixes** while keeping the reroll counter `word(record, 0x0C) == 0`.

## Scope and Pinned Digests

- **PC `3.0.2.0` live-dumped `.text`:** SHA-256 `c255bb751b2336bc5a83b6a07c801a3ab0dcaf72918ea38c778c0effeef76704`
- **PC `3.0.2.0` live-dumped `.rdata`:** SHA-256 `202e35ebd7f2bc822772d093e452cdc4d64e1e314350425e46df507586cf1bb0`
- **Installed `archive_03.bin`:** `ord 66` (`rarity_roll`), `ord 282` (`item`), `ord 483` (`authored_rewards`), `ord 901` (`effect`).
- **Audit implementation under review:** `crates/nioh3-protected/src/pc30001_lifecycle.rs::core_stars()`

## Static Proof (`[PROVEN_STATIC]`)

1. **Fresh Soul Core drops cannot roll two star affixes:**
   - `0x59C2BC` (sole caller `0x202B73` inside `0x202288`, and sole reader of `rarity_roll + 0x54` / `+0xD8` across all 32 callers of `0x71576C`) loads `ord 66 + 0x54 == 1` for R3/R4/R5.
   - At `0x59C38E`, `0x59C2BC` skips star allocation if existing stars are already `>= 1`; otherwise it runs at most `1` star trial (`0x59C3E8..0x59C3FE`).
   - Inside `0x202288` (`0x202CA7..0x202CDF`), non-star random slots reject effects with `effect[+0x20] & 8 != 0`.
   - Table verification: `0 / 96` Soul Cores in `ord 282` carry a star innate effect, and `0 / 16` Soul Core rows in `ord 483` declare `>= 2` star effects.
2. **Shrine Soul Core reroll allows up to two star affixes and unconditionally increments `word(record, 0x0C)`:**
   - Offer generator `0x2357FF4` (called from `0x1FFDD44` and `0x206DBB4`) caps stars at `2` (`0x2358242..0x2358254`: `cmp byte ptr [rsp+0x42], 2; jae 0x235831b`) and seeds its RNG from `word [r14+0x0C] + dword [r14+0x20]` (`0x235832B..0x2358338`).
   - Every traced Shrine Soul Core reroll / commit path unconditionally executes `inc word ptr [reg + 0x0C]`:
     - Offer refresh `0x235482C` (`0x2354856: inc word ptr [rbx + 0xc]`, called from `0x1FFE2CA` in `0x1FFDD44`).
     - Offer accept helper `0x2354878` (`0x2354929: inc word ptr [rdi + 0xc]`).
     - Storehouse / shrine commit `0xFE1AE4` (`0xFE22D8: inc word ptr [reg + 0xc]`).
3. **Whole-binary star-bit scan:**
   - Scanning `.text` for `test byte ptr [reg+0x20], 8` (10 unique functions) and `or byte ptr [...+0x0e/+0x42], 4` found no other Soul Core writer capable of adding a second star affix without incrementing `word(record, 0x0C)`.

## Disposition

- **Keep `core_stars()` fail-closed:** When a Soul Core carries 2 valid offer-pool star affixes and `word(record, 0x0C) == 0`, `core_stars()` continues to return `SoulCoreStarTransition::UnverifiedCounter` (emitting `Finding::MultipleStars` in `unverified`, verdict `unverified`).
- Any relaxation requires live-game record capture confirming a legitimate PC `3.0.2.0` path that leaves `word(record, 0x0C) == 0` (or updates a different counter field).
