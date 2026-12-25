# Loadouts and Shrine Battle Preparation

Shipped on PC 3.0.2.0 in v0.8.22 and refined in v0.8.23. The Workshop adds a local section
to Equipment & Items. Edit stays first. Add, favorites, N3E1 codes and batch
actions retain their entry points. No global navigation changes.

## State and transitions

| State | Event and guard | Outcome |
| --- | --- | --- |
| Edit or Add | Enter with no dirty draft, queue, plan, recovery or pending edit | Suspend cursor polling. Leaving resumes the same owner's preference. Mode changes follow the existing owner reset. |
| Reading | save.loadout_index or runtime.loadout_index, then matching save.loadout_detail or runtime.loadout_detail | Show the selected generation only. Refuse stale source or unsupported data. |
| Viewing | Export with capability | Download only the detail package. No source path, preset name, account, identity, binding or review metadata. |
| Viewing | Import with a selected save and current inventory | save.loadout_review checks original UTF-8 JSON. Live has no import or preparation route. |
| Reviewing | Choose an equivalent local candidate | Replace the token, recheck all choices in the current family and keep only still eligible, selected, non-manual references. Ignore stale responses. |
| Reviewing | Switch family | Request a new scoped review with no selection or acknowledgement. A prepared plan must be discarded first. |
| Reviewed | Select only eligible missing records of one family, no ambiguity | save.prepare_loadout_items consumes one review. An unresolved choice anywhere returns LOADOUT_AMBIGUOUS. Compare returned family, count and references. No selection means no write. |
| Prepared | Cancel or expire | Discard the owned plan or refuse commit. Review again before retry. |
| Prepared | Acknowledge title screen and confirm backup and exact count | SaveSession submits save.commit once with the reviewed plan ID. |
| Uncertain | Recover through save.operation | Never replay. Only a verified committed receipt proves success. Warnings remain visible. Refresh the recipient before another review. |
| Any | Other event, expired review or stale generation | Ignore stale responses, reject invalid transitions or require a fresh read. |

## Bounds

| Field | Legal / safe modded | Storage ceiling | Authority and failure |
| --- | --- | --- | --- |
| Preset | Read only, 1–20 in UI | 0–19 on wire | loadout-extension.json selection, LOADOUT_REFERENCE |
| Package | Closed v1, no modded override | 1 MiB, 30 local references | loadout-package-v1.schema.json and domain loadout MAX_BYTES, LOADOUT_PACKAGE |
| Selection | One family of eligible rows | 1–16 distinct references | save_app/loadout.rs, LOADOUT_CAPACITY or LOADOUT_UNSUPPORTED |
| Item fields | Worker replay and target audit only | No UI binary encoder | LOADOUT_FIELD, LOADOUT_AMBIGUOUS or LOADOUT_STALE |

## Evidence and exclusions

| Version and range | Evidence | Interpretation and unknowns |
| --- | --- | --- |
| PC 3.0.2.0 full preset, 0x80D0 bytes | [E4](../knowledge/versions/pc-v3.00.02/runtime-and-live-evidence.md), observed | One slot persisted. No preset write or activation proof. |
| Public index, detail and review | [Protocol model](../../spec/loadout/README.md), synthetic checks | No new native offsets. Missing labels or totals stay unavailable. Incomplete inventory cannot establish absence. |

| Community scenario | Visible result | Verification |
| --- | --- | --- |
| No community PR | Existing Edit and Add preserved. Loadouts shows both styles and eight shared cores. | Scripted Chromium in Chinese, English, and Japanese; v0.8.22 three-locale outer-EXE walkthrough, v0.8.23 packaged outer-EXE live WebView2 walkthrough (33 screenshots across zh-CN/en-US/ja-JP, native maximize/restore, constrained 820x850 @ 150%, live Loadout, Shrine preset 武家/shortcut checks, 3-locale export/import review with H1 privacy canary, 0 overflow, 0 console/page errors, 0 save drift), v0.8.23 live PC 3.0.2.0 read-only inspection, and Stage 2 save-creation (`37792` slot `1957`, `seed 25390`, `natural`) plus Stage 3A/3B reload persistence are verified. Direct equip and Shrine preset writes remain deferred. |

The model's Read, Review, Prepare, Commit, Recover and Refresh correspond to
the transitions above. Snapshot equality enforces SameReviewedSource.
Save-only admission and the decoded package enforce NoRuntimeMutation and
NoOpaqueImport. Selected references enforce UnchangedUnselected. The session
consumes the plan before dispatch and retains unresolved operation IDs for
NoDuplicateCommit and RecoveryBlocksWrite.

Only missing equipment and cores together, or scrolls separately, may be
created in a backed-up save. Storage stays in place. No auto-equip, direct
preset write, apply, lock, progress, shortcut, clan or prestige changes.

## Matching and diagnostics

Portable equivalence requires both an exact recipe and the same PC 3.0.2.0
eligibility check as local binding. Equipment excludes flag 0x400 at +18,
scrolls require 0x01000000 there, and cores use their independent rule.
When no eligible equivalent remains, an inactive record is unsupported
(ineligible), and a consumed target is unsupported (reserved). Neither
authorizes replacement. In particular a fresh scroll in the canonical
0x06800082 insertion state is present but ineligible. Immediate re-import
leaves it unchanged. Never set a flag to force a match. Filter reserved
targets before the 30-choice limit and revalidate choices on prepare.

The review row's closed exclusion field also identifies an otherwise
constructible item in another family (other_family). Count each reference
once. Eligible is scoped, selected is the exact proposed subset, and unchanged
includes everything outside that subset. Manual construction always requires
explicit selection. Show requested effects and the construction status
before confirmation. Empty allocation pairs (0,0) never assign a value.

Both diagnostic layers select a metadata-only path for all six operations,
including failed jobs. Only the method, elapsed time, byte length, bounded
count and a fixed failure code may enter logs. Never format request or result
objects for this path.

## Reproduction and limits

Run `node apps/workshop/verify-loadout.mjs --out-dir <evidence-directory>` with
the project build root on the delivery volume. The fixture supplies completed
public jobs, an ambiguous match, separate equipment and scroll subsets, and
an unknown commit followed by a receipt lookup. It never reads player files.
The matrix covers 1280×720, 1366×768 and 1920×1080 with 80%, 100%, 125% and
150% text across three locales, plus compact 820×850 at 100% and 150%. Header comparisons use the same shell's Edit
view at each setting. Run `verify-character-draft.mjs --out <directory>` for
the original editing and addition controls.

The save reference exposes a slot and the active snapshot supplies level.
There is no character name in these DTOs. Ambiguous matches carry opaque
references, so the picker numbers the equivalent candidates without showing
tokens or claiming extra distinguishing details. The 30 named Guardian Spirit
entries in `loadout-guardians.json` come from the three PC 3.0.2.0
`Catalog::loadout_names` projections (parameter table 574, excluding dummy
rows and ruby markup). Unknown names remain unavailable. The UI reports
the number of serialized clan benefit rows and never infers clan membership.
