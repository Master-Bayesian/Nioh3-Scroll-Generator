# Passive skills and Mystic Dyad · PC 3.01.01

**A zero raw value can still enable a skill.** Versatility (`8781`) submits group `8235` at zero when enabled at rank 1. Its effect on the next hit survives both tested styles. Mystic Arts use separate selection words. In the controlled sword case, merely filling the second word with 杀人剑 has no effect. With a matching Mystic Dyad, a rear contact rises from 1,005 to **1,206** while its front control stays at 838.

[Research index](combat-research.md) · [History](versatility-and-hit-order.md) · [Equipment route](versatility-loadouts.md) · [Evidence](combat-evidence.json)

## The collector

Archive 03, ordinal 351 has 1,191 rows of 196 bytes. Its skill key at `+18` joins the key at `+00` of ordinal 1094, 1,191 rows of 148 bytes. These sets of keys are equal and unique. A separate key at `351+04` must stay separate. The native rank search at `0x31A5C8 → 0xDD8810` uses the manager's `+598` sorted pointer list, with rank at `1094+04`. All offsets here are hexadecimal.

The `0x319784..0x3199AC` loop checks a local lookup and a global fallback. These runs use an empty local lookup and a synthetic global map at player `+6098`. The controlled node stores the skill key at `+10`, rank at `+1A` and enabled word at `+1C`. Byte `+18` is zero here. Other consumers can read that byte separately. The probes distinguish a missing rank, an in-range rank and a nonzero enable word. The setup does not claim to reconstruct the menu that writes them.

| Rule byte `+B9` | Rules | Rows with submitted-group fields | What the loop does in this domain |
| ---: | ---: | ---: | --- |
| 0 | 799 | 71 | With the first link present, read `1094+64/70`. The 71 rows split into 36 with `052D` and 35 with `F919`. |
| 1 | 275 | 227 | Read up to three groups at `+40/4C/58`, each with a value eight bytes later. Flag bit 0 at `351+1C` diverts 28 rows with groups to selection. |
| 2 | 50 | 0 | Distinct tool branch. All 50 link to the nonzero skill keys of ordinal 414. |
| 4 | 67 | 0 | No group from the tested loop. |

Of the 199 ordinary branch-1 rows with groups, family `+AC` is 23 for 65, 21 for 62 and 22 for 62. The last ten are in weapon families 8, 9 and 12 (3, 6 and 1). Family 23 passed either style. 21 passed style 0, 22 passed style 1. The instruction also permits a weapon match or the bit-6 override for a weapon tag. No row with group data in this branch required that override. Cross-checking both styles and 17 held-family inputs including the absent sentinel gave **40,494** native per-row calls. These single-entry results describe candidates, with no promise they fit together.

## Two shared passives

`8781` and 使役心得 (`EE7F`) offer a matched control. Both are family 23. The former references [volume `959D`](skill-book-rewards.md) and message `034DADAC`. The latter submits `4259` at zero and sets `D+782`. The latter gave no damage history. Tests vary ranks 0, 1 and 2 independently of enabled words 0, 1 and 2. Each of 36 controls runs the entire collector section, a stat build, a contact, an event and a second contact.

| Active rank 1, enabled 1 or 2 | Damage flag `D+6E3` | Prior HP | Next HP |
| --- | ---: | ---: | ---: |
| Versatility, style 0 | 1 | 838 | 873 |
| Versatility, style 1 | 1 | 624 | 650 |
| Summoning Basics, style 0 | 0 | 838 | 838 |
| Summoning Basics, style 1 | 0 | 624 | 624 |

A disabled node or a rank without the matching definition left the hit unchanged. The different weapon and style fixtures mean that only comparisons **within** a row isolate the event.

## Selection and the second word

The 36 branch-1 rows with bit 0 include 28 with groups and eight without. The four calls at `0x3199AC..0x319A16` invoke `0xD10EE0` for the current weapon family, then 21, 22 and 23. The primary selection uses player `+6110 + 8 × index`. These tests use the actual skill keys, empty learned maps and the observed fallback to rank 1. All 36 primary results match the available group fields. An empty group list leaves other possible effects of the skill unresolved.

For the secondary word (`+6112 + 8 × index`), the separate `0x59A248` run uses a player-shaped owner, a built stat block and a held weapon. The instructions at `0x59A2BB..0x59A2CA` test for a missing or out-of-domain weapon index. The dynamic matrix uses mapped weapons. `0x59A40C` first checks the individual byte `D+704+index`. The mask `0x54B5` then selects `D+719` for one set of weapon families and `D+71A` for the other. `F0E7` and `8CE2` grant these respective broad options. `AFD5` grants all. The selection for family 23 was not collected by this weapon-only follow-up.

| Weapon indices | Corresponding individual groups in order |
| --- | --- |
| 0 to 3 | `E16D 336F 75B8 B6E8` |
| 4 to 7 | `FDDA B932 3B94 87E3` |
| 8 to 11 | `58FA 337B 6AFB 5F71` |
| 12 to 15 | `7321 BA9A B2C9 8414` |

The matrix pairs 16 held weapons with no grant, 16 individual grants and three broad grants. Exactly 48 of 320 secondary gates passed. Even with a passing gate the second skill can have an empty group list. `mystic.json` distinguishes gate acceptance, groups before the second pass and groups afterward.

## Why the rear test is useful

On sword family `1909`, primary 活人剑 (`C723`) sets `D+460`, while 杀人剑 (`D609`) sets `D+461`. In `0x6A0232..0x6A028A` the second byte, rear flag `packet+282` and a clear row bit 39 are required. Option `075D` supplies 1.20 via `0x6A050D`. With attack 2,613, the eligible contact goes from physical 660 plus elemental 345 to 792 plus 414. Ki stays about 122.99.

Of 36 controlled contacts, the four changes are the primary 杀人剑 and three secondary cases (matching specific, matching broad, all). A mismatched grant, a front contact, switching the packet family and setting bit 39 all blocked the tested change. Bit 39 also changes the attack source, so its comparisons use its own baseline. The effect of 活人剑 on a defensive action is outside this contact. See `passive-skills.json`, `mystic.json` and their native receipts for all inputs and controls.
