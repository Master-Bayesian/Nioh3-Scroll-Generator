# Grace Seeker — blacksmith observations on PC v3.00.02

These anonymized notes summarize earlier manual tempering sessions. Chinese
labels identify the equipment and Graces as recorded. An **offer** is the
candidate shown by the blacksmith. A **next offer** was read after accepting
the preceding change. A displayed offer alone does not establish acceptance.
Hex IDs below are annotations from the Grace catalog or the retained
regression fixture. The menu did not display internal IDs.

## Paired transitions

| Equipment | Current Grace | Displayed offer | Action and observed result | Next offer |
| --- | --- | --- | --- | --- |
| 雷火旋棍 (tonfa) | 思兼神 Omoikane | 天手力男 Tajikarao | Accepted, now 天手力男 | 思兼神 |
| Follow-up B (item name not repeated) | Unrecorded | 思兼神 Omoikane | Accepted, now 思兼神 | 天手力男 |
| 鬼神面 (mask), Lv. 185 (+37) | 少彦名 Sukunahikona | 大国主 Okuninushi | Screenshot of the menu only | Unrecorded |
| 七杀机关棍 (splitstaff) | Unrecorded | 大国主 Okuninushi | Accepted, now 大国主 | 少彦名 |

The last two observations come from different items. They show both offer
directions without establishing a repeated cycle on either item. Omoikane
can also lead elsewhere, as the chest armor below illustrates.

## Ordinary affix replacement on 摆渡者装束 上衣 (chest armor)

| Step | Current Grace | Grace offer before action | Action | Grace after action | Next Grace offer |
| --- | --- | --- | --- | --- | --- |
| 1 | 福禄寿 Fukurokuju | 大绵津见 Watatsumi | Accept Grace | 大绵津见 | 月读 Tsukuyomi |
| 2 | 大绵津见 | 月读 | Replace the fifth ordinary entry with 坚忍度 (Toughness) +8 | 大绵津见 | 思兼神 Omoikane |
| 3 | 大绵津见 | 思兼神 | Accept Grace | 思兼神 | 摩利支天 Marici |

The player reported the replacement name and the subsequent offers. The
entry index, value and internal IDs come from the earlier regression fixture.
Step 2 changes the offer without changing the current Grace. In a separate
control observation, item B showed 天手力男 both before and after the
Grace change on item A.

### Replay inputs for the Grace draw

The standalone regression case `robe_before_and_after` retained the following
minimal inputs for step 2. These are model inputs, not a raw equipment record.
Use difficulty 4, counter 0, base seed `0x59830001` and zero-based Grace slot 5.

| Slot | Effect ID before step 2 | Roll |
| --- | --- | --- |
| 0 | `0x1DEF` | 100 |
| 1 | `0x9F5C` | 95 |
| 2 | `0x72FB` | 95 |
| 3 | `0x0ADC` | 93 |
| 4 | `0x2C4E` | 91 |
| 5 | `0x47EC` | 99 |
| 6 | `0xFFFFFFFF` (empty) | 0 |

1. Apply the counter-zero draw in `crates/nioh3-domain/src/grace-seeker/mod.rs`.
   The expected offer is 月读 (`0xBABD`).
2. Change only slot 4's effect ID and roll in the draw inputs to
   `0xBA2C` and 99. The fixture expects an LCG high word of 23149
   and 思兼神 (`0xAE01`).
3. Accept that offer in slot 5 with roll 99. The fixture expects a high
   word of 62813 and 摩利支天 (`0x7ECE`).

The high words are regression expectations. Only the named offers were
visible in the game. This replay starts from a known ordinary replacement
and does not reconstruct the full ordinary affix menu.

## Additional accepted Grace changes

For these items the initial Grace was not retained. The middle column is
the Grace actually obtained after one temper, followed by the next offer.

| Equipment | Obtained Grace | Next displayed offer |
| --- | --- | --- |
| 国友铁炮 | 伊邪那美 Izanami | 大山津见 Oyamatsumi |
| 山姥菜刀 | 弁才天 Benzaiten | 建御雷 Takemikazuchi |
| 竹叶雪 | 思兼神 Omoikane | 经津主 Futsunushi |
| 摆渡者装束 上衣 | 福禄寿 Fukurokuju | 大绵津见 Watatsumi |
| 南蛮战甲 头盔 | 伊邪那美 Izanami | 迦具土 Kagutsuchi |

## Limits of the surviving evidence

- **R4 and R5.** The written observations lack reliable per-item rarity
  labels. The mask screenshot preserves its appearance and level. The R5
  default in the standalone fixture cannot establish the original item's
  rarity. Separate in-game coverage of both tiers remains unconfirmed.
- **Restricted Graces.** Three entries (C, D and E in one session) were
  reported as unavailable for tempering. Their Grace names and lock flags
  were not retained together. These reports cannot distinguish a restricted
  Grace from a locked slot. The model classifies 牛头天王, 爱宕权现,
  藏王权现 and 地藏菩萨 as restricted. That classification is not a
  per-Grace in-game observation.
- **Multiple effect IDs per group.** The Toughness trace identifies one
  accepted effect. The mask screenshot shows the Grace offer only. Neither
  records every ordinary candidate with its effect and group IDs. Whether
  the menu offers multiple distinct IDs in one group remains open. The
  one-entry-per-group rule in `menu.rs` is an assumption for these traces.
