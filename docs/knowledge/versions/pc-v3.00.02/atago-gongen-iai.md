# Grace of Atago Gongen and Arts Proficiency damage

**PC v3.00.02 (3.0.2.0) · Offline training ground · 2026-12-20**

The five-piece bonus (琢技造成的伤害增加倍率 +20%) added **0.20 to the physical equipment multiplier** on Arts Proficiency Iai hits. The packet's own Arts Proficiency contribution stayed at 0.344. The extra 0.20 applied to the same sum as ordinary equipment damage bonuses. Multiplying the entire hit or the 0.344 contribution by 1.20 would fail to reproduce the observations.

## Matched hits

We compared the [Grace of Atago Gongen](../pc-v3.00.01/dlc2-endgame-tables-and-graces.md) (爱宕权现的恩宠, `0xEDDE`) above and below the five-piece threshold. Both loadouts retained four-piece Martial Art Damage (武技伤害 +10%). Each run included one ordinary Iai and two Arts Proficiency Iai hits on the same target. We matched attack identifier bytes `B3 91` at packet offset `+0x294` and excluded incoming attacks, zero-damage events and an earlier unequipped trial.

| Active threshold | Iai state | Physical input | Physical equipment multiplier | Physical HP damage per hit |
| --- | --- | ---: | ---: | ---: |
| Four | Ordinary | 4126.86377 | 1.22625 | 5060 |
| Four | Arts Proficiency | 4300.19238 | 1.57025 | 6752, 6752 |
| Five or more | Ordinary | 4126.86377 | 1.24712 | 5146 |
| Five or more | Arts Proficiency | 4300.19238 | 1.79112 | 7702, 7702 |

All six hits dealt zero elemental HP damage and 183.778 Ki damage (rounded). Each physical result equals the truncated product of the two numeric inputs above. The Arts Proficiency input already includes a separate 1.042 factor in both runs. Its source remains open. These captures do not establish a buff-free baseline.

## Isolating the fifth piece

The gear swap also shifted the ordinary equipment multiplier by 0.02087. Subtracting each loadout's ordinary value removes that difference.

```text
Four pieces     1.57025 - 1.22625 = 0.34400
Five or more    1.79112 - 1.24712 = 0.54400
Difference      0.54400 - 0.34400 = 0.20000
```

- **Observed swap gain** was 7702 / 6752 − 1 = **14.07%**. This includes the other gear changes.
- **Estimated bonus alone**, holding the higher loadout fixed, was 1.79112 / (1.79112 − 0.20) − 1 = **12.57%** before truncation. Using the four-piece loadout as the baseline instead gives 0.20 / 1.57025 = **12.74%**.

For a qualifying hit with physical equipment multiplier M before this bonus, the relative gain is 0.20 / M if all other factors stay fixed and no cap intervenes. The [combat manual](../pc-v3.00.01/combat-damage-mechanics.md) places Martial Art Damage in this same pool. Under that model the two listed effects contribute 0.10 + 0.20 on qualifying Iai hits. A three-piece control is still needed to isolate the four-piece contribution. Other moves, elemental damage and other game versions remain untested.

## Runtime evidence

Temporary hardware breakpoints sampled the running executable. The debugger was detached after each run. Only derived values are included here.

- At RVA `0x687B85`, the sampled effect block D had `D+0x168` equal to 0.00 with four pieces and 0.20 above the threshold. It remained present on ordinary hits in the higher loadout. Packet `+0x178` was zero on ordinary hits and 0.344 on both pairs of enhanced hits.
- At `0x68865F` the positive packet contribution gates the path that adds `D+0x168` at `0x6886C2..0x6886D0`. The physical accumulator at `[rsp+0x30]` receives the combined factor via `0x68876A`. The helper at `0x59B2C4` adds the excess over one for positive bonuses.
- At `0x68E1D8` we sampled the physical input at `[rsp+0xDC]` and the equipment accumulator. At `0x68ECAA` we read packet offsets `+0x220/+0x224/+0x228` for Ki, physical HP and elemental HP respectively.
- Version caveat for the shared manual: in this loaded build, `0x68C9CF` lies inside an instruction reading `[rbp+0x11C]`, a stack location. It does not establish the effect field for this bonus. The evidence above uses the separately observed `D+0x168` path.
