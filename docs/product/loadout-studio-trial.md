# Studio 0.8.33 local trial · owned Water Sword

Read only. The Studio save observer owns save selection and the hash-bound index. No second file picker, local script, path in settings, new command, write or change to the portable share package. No public release.

| Current | Event | Guard | Next | Outcome |
| --- | --- | --- | --- | --- |
| Closed | Open | Current supported save, synchronized index and no uncertainty | Reading | Project active only |
| Reading | Read | Same save and snapshot, complete projection | Searching | Evaluate held candidates |
| Reading or searching | Error | Still mounted | Failed | Localized read error or missing dual swords |
| Searching | Complete | Still current, distinct positions | Ready | Advisory result |
| Ready | Select goal | Existing ranked result | Ready | Change visible comparison |
| Any | Close or invalidate | Always | Closed | Discard late response or interrupted job |
| Any | Other | No enabled transition | Same | Ignore |

| Field / mode | Legal range | Modded | Ceiling | Source | Error | Consumer |
| --- | --- | --- | --- | --- | --- | --- |
| Opt-in water | true, active save only | none | current build | loadout-extension.json, save revision, installed resources | LOADOUT_UNSUPPORTED or LOADOUT_STALE | optimizer |
| Record references | null or zero-based within pool | none | 30 positions, 13 candidate bits | ReadOnlySnapshot | LOADOUT_UNSUPPORTED | search |
| Lines | 0 to 7 per record | none | recipe values | existing decoded recipes | LOADOUT_UNSUPPORTED | group totals |

| Version | Field | Evidence | Meaning | Unknown |
| --- | --- | --- | --- | --- |
| PC 3.1.1.0 | item +58, record +30..32, +0A, item +60 and +18C, price +62 | owned_water.py, research/pc30101_combat/tools/panel.py requirements and gate at 316A4C | family, rarity, remodel cost and seven requirements, zero means no requirement | reject |
| PC 3.1.1.0 | stage A6C2D359 | cores.py stage at 716204 | maximum plus for remodel cost, native default 5 | reject absent tag |
| PC 3.1.1.0 | core link +180 to subtype +0C, +4C/+4E, record +42 bit 5 at stride 24 | soul-core-contributions.md, resources.rs | two Magic minima and per-line Yin permission, zero is closed on Yin | reject unresolved |
| PC 3.1.1.0 | effects, groups and tiers | existing recipe and set projection, equipment-group-and-set-pipeline.md, skill-ki-cost.md | selected equipment bonuses and ordinary Ki factor only | omit unmodeled terms |

| Contributor scenario | Intended control | Result | Evidence |
| --- | --- | --- | --- |
| No community PR. Tester lacks development paths. | Simplified Chinese loadout action | Read active slot using packaged workers | Isolated-profile packaged acceptance required |

The score is a bounded comparison of selected gear modifiers. It does not reproduce absolute attack, weight, enemy defense, contact damage, conditional buffs or field DPS. Never substitute this result for the independent private evaluator or its scoreboards.
