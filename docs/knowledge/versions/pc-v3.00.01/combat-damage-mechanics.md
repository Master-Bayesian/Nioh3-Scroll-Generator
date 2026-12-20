# PC v3.00.01 / v3.00.02 combat and damage mechanics (`伤害公式` / `强化武技` / `地狱武技` / `精力伤害`)

> **Scope & Evidence Basis:** Static reverse engineering of unencrypted PC `3.0.1.0` PE sections (`.text` SHA-256 `D411802DCE3CB16AAE3F8BAD61D4640FA342192620BD3037AD5FC42DFB80617D`, `.rdata` SHA-256 `402545CBCDCFFA746FCADFF2A0C506622B70672F08F9BF9FB5DAE2FA15D5E085`) cross-referenced with PC `3.0.2.0` `archive_03` tables (`1,533 / 1,534` / `99.93%` ordinals SHA-256 byte-identical to `3.0.1.0`; only `ord 508` differs — see [pc202-to-pc30001-combat-diff.md](pc202-to-pc30001-combat-diff.md)) and retained PC `2.0.2.0` mechanics research. On-disk PC `3.0.2.0` `.text` is SteamStub-encrypted; executable disassembly below is verified on `3.0.1.0` with byte-identical data tables on `3.0.2.0`.
>
> **Verification Tags:**
> - **`[STATIC]`**: Verified directly from PC `3.0.1.0` machine instructions and/or PC `3.0.1.0`/`3.0.2.0` `archive_03` tables.
> - **`[PC202_LIVE]`**: Proven by live memory capture in PC `2.0.2.0`; not yet re-captured live in PC `3.0.2.0`.
> - **`[OPEN]`**: Not yet statically relocated in PC `3.0.1.0` or not yet live-confirmed in PC `3.0.2.0`.

**Companion docs:** [ethereal-weapons-and-gear-rules.md](ethereal-weapons-and-gear-rules.md), [pc202-to-pc30001-combat-diff.md](pc202-to-pc30001-combat-diff.md), [scroll-and-equipment-generation.md](scroll-and-equipment-generation.md), [dlc2-endgame-tables-and-graces.md](dlc2-endgame-tables-and-graces.md).

---

## 1. Attack-packet evaluation pipeline & output channels (`fn_068476C`) `[STATIC]`

Before damage evaluation runs, `fn_092E630` (`0x092E630..0x092F810`, sole caller `0x092AADA`) populates attack-context flags on `rdi` (passed as `r14` into `fn_068476C`, `0x068476C..0x068ECFD`, the PC `3.0.1.0` counterpart of PC `2.0.2.0` `MAIN` at `0x78CE8C..0x79676A`).

### 1.1 Exact multiplier bucket architecture & output channels

Every multiplier bucket is a 2-float pair `{ float add_acc, float mul_acc }` initialized to `{ 1.0f, 1.0f }` via `fn_0A15B78` (`0x0A15B78`). Incoming factors `v` are accumulated via `fn_059B2C4` (`0x059B2C4`, PC `2.0.2.0` `0x6267D0`):

```c
// Exact accumulator rule (fn_059B2C4, identical to PC 2.0.2.0 0x6267D0):
if (v >= 1.0f) bucket.add_acc += (v - 1.0f);  // additive for bonuses >= 1.0x
else           bucket.mul_acc *= v;           // multiplicative for penalties < 1.0x

float factor = bucket.add_acc * bucket.mul_acc;
```

**Final channel buckets at `0x068DD4F..0x068E83E`:**

| Stack Bucket (init `1.0f`) | Base Register Flow | Hard Cap | Attack-Packet Output | Gameplay Channel (zh-CN / en-US) |
| --- | --- | --- | --- | --- |
| **`[rbp + 0x20]`** | `xmm12` (`← [rbp-0x24] × [rsp+0x30] × [rbp+0xA8]`) → `xmm10` → `xmm6` → `xmm11` | `opt 0xFE0A` = **`999,999`** | **`[r14 + 0x224]`** *(summed into `[r14 + 0x218]`)* | **物理HP伤害 / Physical HP Damage** |
| **`[rbp + 0x48]`** | `xmm13` (`← [rsp+0x60] × [rsp+0x38] × [rbp+0x1FC]`) → `xmm6` → `xmm7` → `xmm10` | `opt 0x254F` = **`999,999`** | **`[r14 + 0x228]`** *(summed into `[r14 + 0x218]`)* | **属性HP伤害 / Elemental HP Damage** |
| **`[rbp + 0x98]`** | `xmm14` (`← [rbp+0x14] × [rbp-0x80] × [rbp+0x90]`) → `xmm11` → `xmm9` → `xmm7` | **`9,999`** *(jointly with `[r14 + 0x22c]`)* | **`[r14 + 0x220]`** *(added to `[r14 + 0x22c]` for `0x250`)* | **主精力伤害 / Primary Ki Damage** |
| **`[rsp + 0x78]`** *(no `rbp` bucket)* | `xmm12` (reloaded at `0x068E393`, `← [rsp+0x78] × [rbp-0x80]`) | **`9,999`** *(jointly with `[r14 + 0x220]`)* | **`[r14 + 0x22c]`** *(added to `[r14 + 0x220]` for `0x250`)* | **次要 / Element-7 精力伤害分量 / Secondary Ki Damage Component** *(jointly proportional-clamped with `[r14 + 0x220]`)* |
| **`[rbp + 0x98]` + `[rsp + 0x78]`** | `xmm9 = [r14+0x22c] + [r14+0x220]`, scaled by `xmm6` (`0x068E61A..0x068E770`) | Derived from `9,999`-capped sum | **`[r14 + 0x250]`** *(skipped unless `target->+0xE8 + 0x80 == 1`)* | **妖怪精力上限削减 / Yokai Maximum Ki Damage** |
| **`[rbp + 0x1B8]`** | `xmm13` (reloaded at `0x068E269`, `← [rbp+0x0C] × [rbp-0x58] × [rbp+0x40]`) | None in `068E7E9` | **`[r14 + 0x238]`** *(scaled by `0xC306` into `[r14 + 0x270]`)* | **属性异常积累 / Elemental Status Buildup**, indexed by `[r14 + 0x230]` (`0..28`) |
| *(Total HP)* | `[r14 + 0x224] + [r14 + 0x228]` | `≤ 1,999,998` | **`[r14 + 0x218]`** | **总HP伤害 / Total HP Damage** |

#### Register-level proof for `[r14 + 0x228]`, `[r14 + 0x220]`, and `[r14 + 0x250]`
1. **Channel assignments:** `[rbp + 0x20]` flows into `[r14 + 0x224]` (**Physical HP Damage**); `[rbp + 0x48]` flows `xmm6 → xmm7 → xmm10 → [r14 + 0x228]` (**Elemental HP Damage**); `[rbp + 0x98]` flows `xmm11 → xmm9 → xmm7 → [r14 + 0x220]` (**Primary Ki Damage**).
2. **Joint `9,999` clamp (`0x068E393..0x068E3C7`):** `xmm12 = [rsp+0x78]` and `xmm9 = [rbp+0x98] × xmm14`. If `xmm12 + xmm9 > 9999.0f`, both are proportionally scaled so their sum equals `9999.0f`.
3. **Target Ki comparison (`0x092F41A..0x092F430`):** Caller `fn_092E630` compares `dword [rdi + 0x220]` directly against `dword [[target + 0x3A0] + 0xAC]` (target Ki pool).
4. **Packet `bit 14 (0x4000)` Ki floor clamp (`0x068E4A9..0x068E51F`):** When `(packet_flags & 0x4000)` is set and `xmm12 + xmm7 >= [target->0x3A0 + 0xAC]`, both are proportionally scaled to `target_ki - 1.0f`.
5. **Action Ki/Break motion value (`0x068560A..0x0685650`):** Reads `u16 [aad + 0x1E]` (Ki damage MV); when `[r14 + 0x287] != 0` and `bit 15 (0x8000)` of `[aad + 0x5A]` is clear, swaps to `i16 [aad + 0x5A]` (guard/break MV). If `[rsp + 0x58] == 7`, copies `xmm1` into `[rsp + 0x78]`.
6. **Yokai Max Ki gate (`0x068E61A..0x068E770`):** Checks `cmp dword ptr [rax + 0x80], 1` where `rax = [target + 0xE8]`. If `!= 1`, jumps directly to `0x068E779` without writing `[r14 + 0x250]`. If `== 1`:
   - `xmm6` starts at `opt 0x4108 = 0.0f`, overridden by `i16(aad + 0x88) × 0.01f` if `> 0` (`fn_0AB7B54`/`fn_0AB7B34`), else `0.1f` (`opt 0x70FA` for `bit 6 (0x40)`, `0xD0DE` for `bit 1 (0x02)`, or `0xAB6B` for `bit 0 (0x01)`).
   - Multiplied by state bonus: **`opt 0xFFE9 = 4.0f`** (when `[target + 0x8AC] != 0 && fn_0683C18`), **`opt 0xBD9F = 1.4f`** (when `[target + 0x8AC] != 0`), or **`opt 0x074F = 2.5f`** (when `fn_0683C18`).
   - Multiplied by `*(f32*)(state + 0xE98)` (`0x068E73D`) and optional `*(f32*)(target + 0x2E6C)` (`0x068E74A`).
   - Stored as `[r14 + 0x250] = ([r14 + 0x220] + [r14 + 0x22c]) × xmm6`.
7. **Downstream accumulation (`0x092A1A7..0x092A24B`):** Accumulates hit-packet outputs into summary record `[rbx]`: `+0x48 += +0x224` (Phys HP), `+0x4C += +0x228` (Elem HP), `+0x50 += +0x220` (Ki), `+0x54 += +0x250` (Yokai Max Ki), and `+0x68 + elem*4 += +0x238` (Status buildup for element `0..28`).
8. **Packet-supplied multiplier inputs (`0x068E1D8..0x068E221`):** `[r14+0x158] → [rbp+0x20]`, `[r14+0x15C] → [rbp+0x48]`, `[r14+0x160] → [rbp+0x98]`, `[r14+0x164] → [rbp+0x1B8]`.

### 1.2 Core damage formula & bucket separation

```text
Base_Phys = (Phys_MV / 100) × 500 × AttackCurve_0x7982(packet_attack)   [500.0f @ 0x0684DD6]
Subtotal  = Base_Phys + AttackDefenseDiffAdjustment
Phys_Out  = trunc(min(999999, Subtotal × ParamFactor × ActionFactor
                                       × EarlyStatusPool × EquipmentPool [rsp+0x30]
                                       × SkillBucket [rbp+0x20] × TargetFactors))
Elem_Out  = trunc(min(999999, ElemBase × ... × EquipmentElemPool [rsp+0x38]
                                       × SkillElemBucket [rbp+0x48] × TargetElemFactors))
Total_HP  = Phys_Out + Elem_Out
```

- **Additive within the same bucket** (bonuses `>= 1.0x`): `add_acc += (v - 1.0f)`.
- **Multiplicative across different buckets**:
  - **Early status pool** (PC `2.02` `rbp-0x48 / rbp-0x18`, PC `3.0.1.0` around `0x0686E6A..0x0686FAF`): Power Pill / Carnage (`0x312`), Versatility (`type 0x6F`, scaled as `obj_mult × (1 + D+0xAAC)` by Susano 7pc), Last Gambit (`0x2BF` → `attacker+0x2E44`), and Unbroken (`type 0x86` → `state+0xE98/+0xE9C`).
  - **Equipment affix pool** (`[rsp+0x30]` Phys HP, `[rsp+0x38]` Elem HP, `[rbp-0x80]` Ki, `[rbp+0x40]` Status): Stance damage (`D+0x10C/0x110/0x114`), Melee Attack Damage (`0x4FEB`), Martial Art Damage (`0xE9B1`), Back Attack (`D+0x1F4`), Zero-Ki (`D+0x35C`), Critical Melee (`D+0x19C`), Arts Proficiency (`D+0x11C`), and the six "Damage Bonus (X)" reflection curves.
  - **Late skill bucket** (`[rbp+0x20]` Phys HP, `[rbp+0x48]` Elem HP, `[rbp+0x98]` Ki): Hell Martial Art (`0x4058`: **`[rbp+0x20]` only**) and Enhanced Martial Art (`0xB6EC`: **`[rbp+0x20]` + `[rbp+0x48]`**; `0x2D09`: **`[rbp+0x98]` only**).
  - **Result:** Both Hell Martial Art (`1.50x..2.10x`) and Enhanced Martial Art (`1.50x` / `1.20x`) are **MULTIPLICATIVE** with standard equipment affixes (`0xE9B1`, `0x4FEB`, stance, reflection bonuses), NOT additive.
- **Hell Low-HP Damage Bonus (`ord 228`, `mgr+0x720`, key `0xA784`, `0x06864FD..0x0686540`) `[STATIC]`:**
  - Triggers when `flag_29A || flag_29B` (`fn_0683FB4`) and `bit 24 (0x0100_0000)` of `packet_flags` is clear.
  - Linearly interpolates `hp_pct = trunc(cur_hp / max_hp × 100.0f)`: **`0% → +50%`, `30% → +20%`, `50% → +15%`, `80% → +10%`, `100% → +5%`**.
  - Enters bucket **`[rbp - 0x08]`** (multiplicative with `[rsp+0x30]` and `[rbp+0x20]`).
  - Pre-existing mechanic with identical breakpoints in PC `2.0.2.0` (`ord 194`).

---

## 2. Weapon flag semantics: `MAIN+0x29A`, `+0x29B`, `+0x29C`

Set in `fn_092E630` (`0x092EC41..0x092ECB4`) before calling `fn_068476C`:

| Flag | Source Check | Exact Meaning | Consumed By |
| --- | --- | --- | --- |
| **`+0x29A`** | `(*(u32*)(weapon + 0x18) >> 20) & 1` *(if `*(u16*)weapon != 0`)* | **Is Crucible / Hell Weapon (`地狱武器`)** (`bit 20 (0x0010_0000)`) | `fn_0683FB4` (`0xA784` Hell low-HP bonus), `[rsp+0x30/+0x38]` `D+0x17C` (`0x0687FAF`) |
| **`+0x29B`** | `(*(u32*)(ord351_row + 0x1C) >> 15) & 1` | **Is Hell Martial Art (`地狱武技`)** (`bit 15 (0x0000_8000)`, `43` skills in `ord 827`). **Never checks `+0x29A` or `weapon+0x10`!** | `fn_0683FB4` (`0xA784`), AND **`0x068E059`** (`fn_25026C8` → `0x4058` into `[rbp+0x20] → [r14+0x224]` only, then **`jmp 0x068E15A`**) |
| **`+0x29C`** | `enh_id = *(u16*)(weapon + 0x12)` matches active skill, `row->+0x24`, or `fn_03F3100(enh_id, skill)` (`ord 351` `+0x70/+0x74/+0x78`) | **Is Enhanced Martial Art Match (`强化武技`)** (`record +0x12`). Set even when `+0x29B == 1`! | **`0x068E099`** (*only reached when `+0x29B == 0`!*). Inherits `sub_0x24` flags if `sub->id_0x18 != 0`. Applies `0xB6EC` (`1.50x`) to `[rbp+0x20] → [r14+0x224]` + `[rbp+0x48] → [r14+0x228]` for `bit 20 (0x0010_0000)`, or `0x2D09` (`1.20x`) to `[rbp+0x98] → [r14+0x220]` for `bit 21 (0x0020_0000)`. |

### 2.1 Exact effects of Enhanced vs Hell Martial Arts

| Category | Flag (`ord 351 +0x1C`) | Table Constant | `[rbp+0x20] → [r14+0x224]` Phys HP | `[rbp+0x48] → [r14+0x228]` Elem HP | `[rbp+0x98] → [r14+0x220]` Ki (`→ +0x250` Yokai Max Ki) | Familiarity Scaling? |
| --- | --- | --- | ---: | ---: | ---: | :---: |
| **Enhanced Martial Art (HP type)** | `bit 20 (0x0010_0000)` | `ord 616` `0xB6EC` = `15 × 0.1f` | **`1.50x` (`+50%`)** | **`1.50x` (`+50%`)** | `1.00x` (`+0%`) | **NO** (fixed `0..99,900`) |
| **Enhanced Martial Art (Ki type)** | `bit 21 (0x0020_0000)` | `ord 616` `0x2D09` = `12 × 0.1f` | `1.00x` (`+0%`) | `1.00x` (`+0%`) | **`1.20x` (`+20%`)** | **NO** (fixed `0..99,900`) |
| **Hell Martial Art** | `bit 15 (0x0000_8000)` | `ord 1333` `0x4058(tier-1, rarity)` | **`1.50x → 2.10x`** (R5) | `1.00x` (`+0%`) | `1.00x` (`+0%`) | **YES** (discrete step curve) |
| **`record +0x12` = `0x0606` / `0x6EB6`** | Both `bit 15 (0x0000_8000)` & `bit 20 (0x0010_0000)` | Preempted by `+0x29B` branch! | **`+0.0%` extra** | **`+0.0%` extra** | **`+0.0%` extra** | Dead roll (`废词条`) |

- **Why `record +0x12` contradicts official tutorial `0x0412E356`:** The tutorial claims Enhanced Martial Arts scale with weapon familiarity. In PC `3.0.1.0` / `3.0.2.0`, the `+0x29C` branch never calls `0x7161D8` or reads `record +0x14` (familiarity) — only Hell Martial Arts (`+0x29B` → `0x25026C8` → `0x4058`) read familiarity.
- **Why `0x0606` (`旭光` / Morning Light) and `0x6EB6` (`地杀` / Arise) are dead rolls on `record +0x12`:** In PC `2.0.2.0`, both skills carried only `bit 15 (0x0000_8000)` (`0x0606`: `0x8404`, `0x6EB6`: `0x8004`). DLC2 added `bit 20 (0x0010_0000)` (`0x0010_8404`, `0x0010_8004`), making them the only `2` Hell skills admitted into the `record +0x12` picker (`fn_02504408`). When executed, `fn_092E630` sets both `+0x29B = 1` and `+0x29C = 1`, and `0x068E059` jumps unconditionally past `0x068E099`. Both skills automatically receive `1.50x → 2.10x` Physical HP damage on **any** R5 weapon (ordinary or Hell) once usable; rolling them on `record +0x12` contributes **`+0.0%`**.

### 2.2 Hell Martial Art (`bit 15 (0x0000_8000)` / `+0x29B`) discrete step table (`ord 1333` `0x4058` & `0x3464`)

| Raw Familiarity (`+0x14`) on R4/R5 | `tier` | `lvl` (`tier-1` clamped) | R0 | R1 | R2 | R3 | **R4 (Divine)** | **R5 (Ethereal)** |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `0 .. 29,999` (`0..299`) | `0` | `0` | `1.00x` | `1.10x` | `1.20x` | `1.30x` | **`1.40x`** | **`1.50x`** |
| `30,000 .. 54,999` (`300..549`) | `1` | `0` | `1.00x` | `1.10x` | `1.20x` | `1.30x` | **`1.40x`** | **`1.50x`** |
| `55,000 .. 74,999` (`550..749`) | `2` | `1` | `1.10x` | `1.21x` | `1.32x` | `1.43x` | **`1.54x`** | **`1.65x`** |
| `75,000 .. 89,999` (`750..899`) | `3` | `2` | `1.20x` | `1.32x` | `1.44x` | `1.56x` | **`1.68x`** | **`1.80x`** |
| `90,000 .. 99,899` (`900..998`) | `4` | `3` | `1.30x` | `1.43x` | `1.56x` | `1.69x` | **`1.82x`** | **`1.95x`** |
| `99,900+` (`999`) | `5` | `4` | `1.40x` | `1.54x` | `1.68x` | `1.82x` | **`1.96x`** | **`2.10x`** |

- Formula: `(1.0 + 0.1 × rarity) × (1.0 + 0.1 × lvl)`. Byte-for-byte identical between PC `2.0.2.0` (`ord 1119`), PC `3.0.1.0`, and PC `3.0.2.0` (`ord 1333`).
- First step jump does **not** occur until familiarity **`550`** (`55,000`).

---

## 3. Complete Enhanced Martial Arts breakdown by weapon family (`ord 351`) `[STATIC]`

**Totals across `ord 351` (`1,191` rows; `0` rows set both `bit 20 (0x0010_0000)` and `bit 21 (0x0020_0000)`):**
- Raw `ord 351`: **`318`** rows with `bit 20 (0x0010_0000)` (`317` melee + `1` unreachable `idx = 23` `0xEC73` 空手夺白刃 / Composure), **`89`** rows with `bit 21 (0x0020_0000)` (`84` legal melee + `5` excluded child variants). Total = **`407`**.
- Pre-exclusion melee (`idx 0..15`): **`406`** (`317` `bit 20` + `89` `bit 21`).
- Excluded by `map_0x38` (`+0x70/+0x74/+0x78`): **`53`** (`48` `bit 20` + `5` `bit 21`).
- **Legal melee pool (`fn_02504408`, `353` total):** **`269`** `bit 20 (0x0010_0000)` (**`267` effective** + `2` dead-roll Hell skills `0x0606`/`0x6EB6`; includes `2` unnamed skills `0xCCF6` & `0x5E25`) + **`84`** `bit 21 (0x0020_0000)`.

### 3.1 Per-family counts (`bit 20 (0x0010_0000)` HP vs `bit 21 (0x0020_0000)` Ki)

| `idx` | Weapon Family (zh-CN / en-US) | Legal `bit 20` (`+50%` HP/Elem) | Legal `bit 21` (`+20%` Ki) | Legal Total | Excl. `bit 20` | Excl. `bit 21` | Notable Legal `bit 21` (`+20%` Ki, NOT `+50%` HP) |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | --- |
| `0` | 太刀 (武士) / Sword (Samurai) | `21` | **`5`** | `26` | `6` | `0` | `0xB953` 踢击/Kick, `0xA383` 逆波/Backwave, `0x5646` 暗影剑/Shadow Sword, `0x60C7` 剑气/Sword Ki, `0x5EC0` 踢退/Fending Kick |
| `1` | 忍者刀 (忍者) / Ninja Sword (Ninja) | `13`\* | **`3`** | `16` | `0` | `0` | `0xF465` 车踢/Wagon Kick, `0x4010` 扫踢/Kickslash, `0x906C` 鹰爪/Falcon Kick |
| `2` | 双刀 (武士) / Dual Swords (Samurai) | `19` | **`3`** | `22` | `5` | `2` | `0x4226` 风神/God of Wind, `0x0B59` 月影/Moon Shadow, `0x1075` 不逊罚/Punish the Proud |
| `3` | 双忍者刀 (忍者) / Dual Ninja Swords (Ninja) | `9` | **`6`** | `15` | `1` | `0` | `0xD2AF` 月影/Moon Shadow, `0xC090` 风卷/Spinning Gale, `0x729D` 发条突刺/Coiled Spring, `0x13DC` 州流/Drifting Counter, `0x150F` 繁雨/Endless Rain |
| `4` | 枪 / Spear | `19` | **`6`** | `25` | `3` | `0` | `0x4F07` 捕缚/Twirl, `0x31CA` 空木踢/Pole Kick, `0x5010` 闪身/Body Swap, `0x0057` 云霓/Rainbow Ruse, `0x1A0C` 枪压/Spear Shove |
| `5` | 斧 / Axe | `14` | **`8`** | `22` | `3` | `0` | `0x0D9B` 天地/Heaven and Earth, `0x2983` 拨云/Cloud Crush, `0xCA98` 轰压/Roar, `0x6087` 碎弓手/Southpaw, `0x05C6` 岩槌/Stone Mallet |
| `6` | 锁镰 / Kusarigama | `17` | **`6`** | `23` | `4` | `1` | `0x8CB3` 缠击/Tangle Strike, `0x877D` 足缄/Foot Sweep, `0x8265` 八重垣/Masterful Guard, `0x9A49` 退击/Retreating Strike, `0x4DEA` 疾风踢/Whirlwind Kick |
| `7` | 大太刀 / Odachi | `23` | **`6`** | `29` | `1` | `0` | `0x93C3` 轰雷/Groundquake, `0xB364` 里槌/Tail Strike, `0xB3AB` 荒波/Crashing Waves, `0xF562` 牛突/Charging Bull, `0x89B9` 逆水/Retrograde Flow |
| `8` | 旋棍 / Tonfa | `15` | **`6`** | `21` | `4` | `0` | `0x22A9` 虎颚破/Tiger Bite, `0x4D48` 金城汤池/Impenetrability, `0x44A6` 推突/Shove, `0xC500` 寸劲/Urgency, `0xEFD1` 飞锥/Flying Drill |
| `9` | 手斧 / Hatchets | `26`\* | **`7`** | `33` | `6` | `0` | `0xD220` 鬼挫/Demon Undercut, `0x1C9C` 茨垣/Spiked Wall, `0x0B81` 伏蟹/Spinning Crab, `0x4016` 周天发止/Heaven's Clash, `0xD6DD` 连钟/Bell Ringer |
| `10` | 薙刀镰 / Switchglaive | `26` | **`5`** | `31` | `2` | `0` | `0x4D69` 印堂锋/Mind's Edge, `0x3C27` 眩惑锋/Blinding Edge, `0xE125` 地旋刃/Skyward Blade, `0x4000` 虚空脚/Kibosh Kicker, `0x87BE` 薙丛/Thicket Sweeper |
| `11` | 机关棍 / Splitstaff | `13` | **`7`** | `20` | `3` | `1` | `0xDFC8` 压胫/Shin Crusher, `0xF8BE` 横击棍/Side Splitter, `0x6CA7` 皓月棍/Radiant Moon, `0x2E00` 虚空棍/Fill the Void, `0xA9D0` 缠挥/Wrapping Flail |
| `12` | 手甲 (武士) / Cestuses (Samurai) | `15` | **`5`** | `20` | `5` | `1` | `0x70C6` 手刀击/Knifehand Strike, `0x2074` 驱钟馗/Reckless Charge, `0xD478` 旋踢/Spinning Kicks, `0xF54D` 崩矢仓/Battering Ram, `0xCF35` 天地一扫/Heaven and Earth Sweep |
| `13` | 手甲钩 (忍者) / Talons (Ninja) | `14` | **`3`** | `17` | `5` | `0` | `0xF483` 旋踢/Spinning Kicks, `0x6A48` 跃鹿/Flying Buck, `0x8CFB` 逆蜻蛉/Dragonfly Reversal |
| `14` | 盾矛 (武士, DLC2) / Hoko & Shield (Samurai) | `14` | **`5`** | `19` | `0` | `0` | `0x5695` 岩打/Stone Fist, `0x271B` 拂地/Low Sweep, `0xD67F` 冲破/Shield Bash, `0x60F5` 破城冲/Rending Charge, `0x0551` 峻拒/Defiant Spurn |
| `15` | 盾矛 (忍者, DLC2) / Hoko & Shield (Ninja) | `11` | **`3`** | `14` | `0` | `0` | `0xBB03` 蹴闪/Cyclone Kick, `0x275D` 轰震/Roaring Tremor, `0x55DF` 风波/Storm Surge |
| **Sum** | **All 16 Melee Families** | **`269`** *(267 eff.)* | **`84`** | **`353`** | **`48`** | **`5`** | — |

*\*`idx = 1` includes dead-roll `0x0606` (旭光 / Morning Light); `idx = 9` includes dead-roll `0x6EB6` (地杀 / Arise). `idx = 0` includes unnamed `0xCCF6` (`sub_0x24 = 0x7883`); `idx = 14` includes unnamed `0x5E25` (`sub_0x24 = 0x99AF`).*

### 3.2 The 5 excluded `bit 21 (0x0020_0000)` child variants (inherited via `fn_03F3100`)

1. `0x40A6` 风神 贰 / God of Wind II (Dual Swords) ← parent `0x4226` 风神 / God of Wind
2. `0x8978` 风神 叁 / God of Wind III (Dual Swords) ← parent `0x4226` 风神 / God of Wind
3. `0xA109` 缠击 贰 / Tangle Strike II (Kusarigama) ← parent `0x8CB3` 缠击 / Tangle Strike
4. `0x7ECF` 压胫 贰 / Shin Crusher II (Splitstaff) ← parent `0xDFC8` 压胫 / Shin Crusher
5. `0x96E6` 讨恶鬼 / Dreadslayer (Cestuses) ← parent `0x2074` 驱钟馗 / Reckless Charge

---

## 4. Major combat curves, buffs & stacking reference (PC `3.0.1.0` / `3.0.2.0`)

### 4.1 Attack curve `0x7982` (`ord 228`, **updated in DLC2**) `[STATIC]`

Used in `Base_Phys = (Phys_MV / 100) × 500 × AttackCurve_0x7982(packet_attack)` (`0x0685D77`, `500.0f @ 0x0684DD6`). Linearly interpolated between breakpoints:

| Attack (`+0x08`) | `0` | `100` | `200` | `300` | `500` | `700` | `900` | `1100` | `1300` | `1500` | `2300` | `3000` | `4100` | **`7800`** | **`11000`** | `909300` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Multiplier** | `0.9` | `1.0` | `1.225` | `1.425` | `1.825` | `2.2` | `2.55` | `2.85` | `3.1` | `3.3` | `4.1` | `4.8` | `5.9` | **`9.6`** | **`11.0`** | `911.1` |

- **Soft-cap above `7,800` attack:** Marginal slope drops from **`+0.001/atk`** (`2,300..7,800`) to **`+0.0004375/atk`** (`7,800..11,000`, `-56.25%`). At `9,300` attack, PC `3.0.x` yields **`10.25625`** vs PC `2.0.2.0` **`11.1`** (`-7.6%`).

### 4.2 Secondary attack curve `0xD6A4` (`ord 228`, **updated in DLC2**) `[STATIC]`

Selected at `0x0685D80..0x0685D98` when `attack->+0x298 != 0`:
`0→0.0, 75→0.72, 95→1.35, 110→1.5, 135→2.55, 145→3.4, 230→4.55, 250→5.5, 300→6.5, 320→6.8` (PC `2.0.2.0` stopped at `300→6.0`).

### 4.3 Reflection, Arts Proficiency, Soul Purge & Backwater curves (unchanged vs PC `2.0.2.0`)

- **Six "Damage Bonus (X)" curves (`ord 1333`, `mgr+0x718`, `[STATIC]` byte-identical to PC `2.0.2.0`):**
  - Equipment Weight (`0x8E2D`, `0x0230CD2D`), Ninjutsu Power (`0x4F75`, `0x0230A779`), Onmyo Magic Power (`0x5731`, `0x0230A839`), Agility (`0x4354`, `0x0230C775`), Enemies Defeated (`0xF361`, `0x02309D45`), Familiarity (`0xDD41`, `0x023095A0`).
  - Grades `g0..g17` map identically to `D-, D, D+, C-, C, C+, B-, B, B+, A-, A, A+, AA-, AA, AA+, AAA-, AAA, AAA+`.
- **Backwater / Desperation Ki Reduction (`0xB3A8`, `ord 1333`, `0x0AB99A1`) `[STATIC]`:** `≤50%→5%`, `60%→15%`, `70%→30%`, `≥80%→40%`.
- **Arts Proficiency (`0xEACD`, `ord 228`) `[STATIC]`:** `10→1.00, 200→1.10, 400→1.20, 600→1.25, 800→1.30`.
- **Soul Purge Talisman (`0x17D`; curves `0x1C32` & `0x8978`, `ord 228`) `[STATIC]` / `[PC202_LIVE]`:** `300/550/750/900/999` fam → `1.350/1.375/1.400/1.425/1.450` attack, `+180/+210/+240/+270/+300` Luck. `[PC202_LIVE]` for `1.45x` multiplying with Carnage `0x312` inside `+0x7C`.
- **Susano 7pc (`0xFB19`, `ord 273`) `[STATIC]` / `[PC202_LIVE]`:** Reward group `0xE2CD = 200` (`D+0xAAC = 0.20`) byte-identical to PC `2.0.2.0`; scales Versatility (`type 0x6F`, 9 stacks `1.042..1.420 → 1.2504..1.704`) as `obj_mult × (1 + D+0xAAC)`. `[PC202_LIVE]` for stacks `1..4` and stack `3` + Carnage additive stacking in the early pool.
- **Unbroken (`type 0x86`, 10 stacks `1.05..1.50`) `[STATIC]` / `[PC202_LIVE]`:** `state+0xE98` (`0x068E741`) & `state+0xE9C` (`0x0685179`) present in PC `3.0.1.0`; `[PC202_LIVE]` for 4 vs 0 stacks.
- **Status / enemy debuffs:**
  - Saturation (`0x22F`, `0x0687794`, `D+0x358`): `×1.20` physical taken `[PC202_LIVE]`.
  - Weakness (`0x347`, `0x0684CDA`): `×1.20` both taken (shares group with Tsukuyomi 3pc `1.10`, non-stacking).
  - Confusion (`type 10`, keys `0x2E9/0x1D8/0x15`): `×1.40` (2 elements) / `×1.70` (3–4 elements) `[PC202_LIVE]`.
  - Zero-Ki (`D+0x35C`, `0x06877DC`), Back Attack (`D+0x1F4`, `0x06888A8`), High Stance (`D+0x10C`, `0x0686748`), Critical Melee (`D+0x19C`, `0x0686486`), Arts Proficiency (`D+0x11C`, `0x068C9CF`).
  - Last Gambit (`0x2BF` → `attacker+0x2E44`, `0x0686E6A`) enters bucket `[rbp]` (early physical pool).

---

## 5. Key PC `3.0.1.0` RVA reference table

| Role | PC `2.0.2.0` RVA | PC `3.0.1.0` RVA | Status |
| --- | --- | --- | --- |
| Attack flag setup (`+0x29A/B/C`) | — | `0x092E630` (`0x092EC41..0x092ECB4`) | `[STATIC]` |
| Core damage evaluation (`MAIN`) | `0x078CE8C..0x079676A` | `0x068476C..0x068ECFD` | `[STATIC]` |
| Bucket init (`{1.0f, 1.0f}`) | — | `0x0A15B78` | `[STATIC]` |
| Bucket accumulator (`gain+, pen*`) | `0x06267D0` | `0x059B2C4` | `[STATIC]` |
| Base `500.0f` load | — | `0x0684DD6` | `[STATIC]` |
| Hell Low-HP (`0xA784`, `ord 228`) | — | `0x06864FD..0x0686540` | `[STATIC]` |
| Hell Martial Art branch (`+0x29B`) | — | `0x068E059..0x068E094` | `[STATIC]` |
| Enhanced Martial Art branch (`+0x29C`) | — | `0x068E099..0x068E155` | `[STATIC]` |
| Hell multiplier helper (`0x4058`) | — | `0x25026C8` | `[STATIC]` |
| Familiarity tier helper (`0x3464`) | — | `0x07161D8` | `[STATIC]` |
| `ord 1333` (`bonus_curve`) lookup | — | `0x0716284` | `[STATIC]` |
| `ord 228` (linear curve) lookup | — | `0x06FCED4` → `0x06FCD98` | `[STATIC]` |
| `D` / effect bank getter | — | `0x06833A8` | `[STATIC]` |
| Yokai Max Ki (`+0x250`) block | — | `0x068E61A..0x068E770` | `[STATIC]` |
| Six reflection curve dispatchers | `0x0791A70..0x0791BB4` | `0x0230CD2D` (`8E2D`), `0x0230A779` (`4F75`), `0x0230A839` (`5731`), `0x0230C775` (`4354`), `0x02309D45` (`F361`), `0x023095A0` (`DD41`) | `[STATIC]` |
| `0x312` / `0x17D` / `0x2BF` / `0x6F` constructors & dispatch | `0x078F2B2..0x078F439`, `0x02081464` | Only `attacker+0x2E44 @ 0x0686E6A` and `D+0xAAC @ 0x0688AE2/0x06895F7` located | `[OPEN]` |

---

## 6. Verified vs open boundaries

- **`[STATIC]` Verified (`PC 3.0.1.0 .text` + `PC 3.0.1.0/3.0.2.0 archive_03`):**
  - Exact channel mappings: `[rbp+0x20] → [r14+0x224]` (Physical HP, cap `999,999`), `[rbp+0x48] → [r14+0x228]` (Elemental HP, cap `999,999`), `[r14+0x218]` (Total HP), `[rbp+0x98] → [r14+0x220]` (Primary Ki, jointly clamped to `9,999` with `[r14+0x22c]`), `[r14+0x250]` (Yokai Max Ki), and `[r14+0x238]` (Status buildup).
  - Exact branch order (`+0x29B` preempts `+0x29C`), fixed `0xB6EC` / `0x2D09` Enhanced Martial Art multipliers, `0x4058` Hell Martial Art step curve, `0x0606`/`0x6EB6` dead-roll behavior, and `0xA784` Hell low-HP bonus in `ord 228` (`mgr+0x720`).
  - Complete 16-family breakdown (`269` legal `bit 20 (0x0010_0000)` = `267` effective + `2` dead rolls; `84` legal `bit 21 (0x0020_0000)`; `53` excluded; `1` unreachable).
  - Updated DLC2 `0x7982` attack curve (`7,800..11,000` soft-cap) and `0xD6A4` curve (`300→6.5, 320→6.8`).
- **`[OPEN]` Open boundaries:**
  - Live PC `3.0.2.0` gameplay confirmation (encrypted `.text` not dumped on disk) for `0x068E059` branch order, `0x068E61A` Yokai Max Ki behavior, and `0x7982` high-attack soft-cap.
  - Full static relocation of PC `2.0.2.0` `0x312` (Power Pill / Carnage), `0x17D` (Soul Purge), `0x6F` (Versatility `0x2081464`), `0x2BF` (Last Gambit producer), and `0x86` (Unbroken event producer) inside PC `3.0.1.0`.
  - Exact gameplay label of `[r14+0x22c]` (when `[rsp+0x58] == 7` vs default) and the `0x683C18` / `[target+0x8AC]` Yokai Max Ki state flags (`4.0x` / `1.4x` / `2.5x`).
  - Exact meaning of the `2` nonzero set-bonus changes (`0x9007`, `0xE7D4`), `ord 508`, and the `11` non-combat changed `optional_multiplier` keys.
