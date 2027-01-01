# Legacy modifier comparison · owned Water Sword

Read only. The Studio save observer owns save selection and the hash-bound index. No second file picker, local script, path in settings, new command, write or change to the portable share package.

| Current | Event | Guard | Next | Outcome |
| --- | --- | --- | --- | --- |
| Closed | Open | Current supported save, synchronized index and no uncertainty | Reading | Project active only |
| Closed | Request from the navigation | None. `optimizerGate` names what is missing | Closed, or Open once the same guard holds | The request is used once. Choosing a section by hand drops it |
| Reading | Read | Same save and snapshot, complete projection | Searching | Evaluate held candidates |
| Reading or searching | Error | Still mounted | Failed | Localized read error or missing dual swords |
| Searching | Complete | Still current, distinct positions | Ready | Advisory result |
| Ready | Select goal | Existing ranked result | Ready | Change visible comparison |
| Any | Close or invalidate | Always | Closed | Discard late response or interrupted job |
| Any | Other | No enabled transition | Same | Ignore |

| Field / mode | Legal range | Modded | Ceiling | Source | Error | Consumer |
| --- | --- | --- | --- | --- | --- | --- |
| Opt-in water | true, active save only | none | current build | loadout-extension.json, save revision, installed resources | LOADOUT_OPT_GAME, LOADOUT_OPT_REVISION, LOADOUT_OPT_SELECTION or LOADOUT_STALE | optimizer |
| Record references | null or zero-based within pool | none | 30 positions, 13 candidate bits | ReadOnlySnapshot | [ReadScope](optimizer-read.md) failures, including LOADOUT_OPT_LINKS or LOADOUT_OPT_ALIAS | search |
| Lines | 0 to 7 per record | none | recipe values | existing decoded recipes | LOADOUT_OPT_RECORD | group totals |
| Optional read_notice | physical 0 to 30, excluded 0 to 8192 | none | per snapshot | verified physical links and omitted candidates | invalid response | optimizer notice |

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

## Verification

- The worker verifies the installed file version and save revision, rechecks the snapshot, resolves unique owned rows and uses the current equipment resource table. The response contains anonymous row indices and selected line metadata. The implementation retains the existing scope of the share, import and commit paths.
- Open and Invalidate in tools/water-desktop/StudioWater.tla correspond to the mount and snapshot-key guards in LoadoutPanel. Read, Finish, Error, Lock and Close map to WaterOptimizer effects, selection and cleanup. A dismissed request cannot publish a late result. Ignoring invalidation must violate OnlyCurrentSave with Fault = TRUE.
- Score includes the held dual, armor, accessories, current scroll, eligible core lines, Samurai set rewards and cross-style set rewards. Omit ordinary effects of stowed melee and ranged weapons. Use the gear-only Ki factor before fixed agility. Sample contacts use a 1237 budget and 0.95 agility multiplier with no regeneration. A non-dual character gets a clearly marked simulated reference weapon. All candidates compete in each ranking, including every allowed pair swap. Scores never establish a global optimum.
- Run the TypeScript focused tests with the project tsx runner and the protected loadout Rust tests. The four cost vectors in water-sword.md must yield 36, 40, 38 and 44 contacts. On a packaged build use node apps/tauri/verify-studio-water.mjs EXE USER_OWNED_COPY FRESH_OUTPUT_DIRECTORY. This acceptance fixture targets the owner's level-639 slot 02 and independently established slot counts. Never check in a save or install path.
