# Read-only optimizer compatibility in Studio 0.8.33

Local trial only. This refines the [Studio trial](loadout-studio-trial.md) Read and Error actions. It never grants a preset binding, export field, equip capability, or write permission. The ordinary inspector, writer and recovery paths retain their identity requirements.

| State | Event and guard | Next | Evidence or output |
| --- | --- | --- | --- |
| Closed | Supported index, active synchronized snapshot | Reading | Existing save observer, no new file picker |
| Closed | Earlier save format | Closed | Explain the required save format beside the disabled action |
| Reading | Active, installed PC 3.1.1.0 and matching revision | Resolve | Check the source snapshot before projection |
| Resolve | One physical bank and row per non-empty forward pointer, matching payload, compatible role and equipment backlink | Project | Retain every active record, including rows missing a write identifier |
| Resolve | Unknown layout, missing bank, conflicting active references, invalid role or backlink | Failed | Typed reason, never silently substitute an empty slot |
| Project | Combat row with stale worn backlink, unique identity, valid key and recognized gear | Project | Admit as read-only unequipped candidate anchored on active equipment links and disclose nonzero `stale_worn` count |
| Project | Non-active row with duplicate/missing identity or missing key | Project | Omit only that candidate and count it |
| Project | Fixed Yin | Project | Resolve by physical row, never make it a Yang candidate |
| Project | All active records resolved | Searching | Return row ordinals scoped to this snapshot, plus nonzero anonymous read notices |
| Searching | Valid complete report or native budget limit | Ready | Validated witnesses or bounded fallback |
| Searching | Inconsistent projection, catalog, or incomplete native report | Failed | Dedicated reason per outcome |
| Reading, searching or ready | Close or source change | Closed | Discard the prior job and its report |

The optimizer uses a physical (bank, row) reference from the selected save for both sides of each comparison. Accessory, weapon and core duplicates within a page are rejected. A legitimate shared item in the other style has one row. A repeated non-sentinel serial on different active rows is a conflict. Only physically verified active rows may be retained without write eligibility. No serial is used as a fallback row lookup. A non-active inventory row whose payload carries a stale worn flag while no active equipment slot points to it is admitted read-only as an unequipped candidate only when its identity is unique (`owners == 1`, non-sentinel) and its key is valid; it is disclosed via `stale_worn` and never relaxes active-link checks or write-path validation. The combat counter advances only after the row passes gear and effect validation. The legacy water response has no disclosure field and excludes these rows. ReadScope models these two rejected paths as `filtered` and `legacyStale`. `OnlyAdmitted` forbids false notices and `StaleDisclosed` forbids missing notices. Remaining copies with conflicting serials are excluded. An advisory count has no authority in a write path.

Diagnostics use closed error codes, fixed reader labels and job stages only. No paths, names, account tokens, hashes, serials, equipment payloads, job IDs or worker text are displayed by the diagnostic control or included in its clipboard contents. The measured elapsed time is per transport operation. A short final observation does not establish how long the search ran.

The StudioWater model controls lifetime. The ReadScope model checks verified active retention, fixed Yin exclusion and fail-closed ambiguity. A counterexample explicitly models dropping the active item with a missing identifier. Regression coverage includes a packaged 3.1.1.0 save with an equipped torso missing its write key, a clean save and a legacy save. Only disposable copies are used.

## Exact lookup of each effect word

In `water::project` the physical binding happens before any line is examined. A fixed-size payload has seven lines. A full empty sentinel, a zero alias on a scroll or a core line disabled by its Magic/permission gate has no score and generates no warning. For a remaining line, `recognized` uses the entire unsigned word at entry +4 as the lookup key. Never narrow it by truncation or recover an effect from the prefix. An active scroll with an exact, nonempty alias contributes even with a zero prefix. Inactive scrolls do not add a set marker to the other page during the current build. In the two-page control, the active scroll changed the count from five to six on the first side and from two to three on the second. The latter also supplied 360 Life from another zero-prefix line. These are combat observations only. The editing and legality gates are unchanged. The selected projection is the only input to both the native and fallback solvers.

| Read outcome | Action |
| --- | --- |
| Non-scroll 0xFFFF0000, group zero and value zero | Count a zero tail and keep the item, even with nonzero flag bytes |
| Other wide key or missing exact key | Count a diagnostic omission and retain the other effects |
| A scored value outside the solver's signed input range | Exclude that operand before any unsigned conversion. A solver bound is not an item legality rule |
| Known line | Append to the same item. Preserve non-scoring metadata bits |

The optional omitted-line count includes all affected inventory records. Only affected worn lines carry a reason, one-based line number and one or two zero-based positions. The UI resolves item names locally and limits its coverage claim to recognized lines. Nothing here establishes storage, lifecycle, generation or write semantics.

`EffectRead.Classify` models the per-line decision. `Publish` retains the two known neighbors and publishes the record. Invariants `NeverRejectWholeOutfit`, `RetainEveryRecord`, `UseExactKeys`, and `DiscloseOmissions` correspond to the four fault cases abort, drop, alias and silent. The normal model, each negative control, Rust tests and isolated package runs are separate checks.

Reproduce with `optimizer_line_audit` on a disposable current-format input. Its optional fourth process argument writes a new negative control where zero tails alone are replaced with full empty sentinels. Never load controls in the game. Run `apps/tauri/verify-studio-record.mjs` with the old executable, unmodified disposable input, fresh work directory and `old-record`. Run the same procedure on the control with `neutral`, then test the fixed executable with the unmodified input and `tester`. Check equality of the two successful calculation digests, all weapon and objective switches, and original hashes. `optimizer_record_fixture` covers wide weapon, armor, scroll, Yang, Yin and spare-item slots as well as mixed conditions and equal empty-line controls.
