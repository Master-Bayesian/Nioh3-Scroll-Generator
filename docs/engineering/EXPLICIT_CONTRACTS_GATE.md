# Explicit Contracts Engineering Gate

Before coding a change to domain boundaries, edit modes, wire contracts, or native structs and descriptors, complete the four tables in the task plan or PR. Apply the same gate when integrating a community PR. Mark inapplicable rows with the reason and resolve applicable gaps before implementation.

| Required table | Columns | Acceptance |
| --- | --- | --- |
| Explicit State & Transition | Current state, event, guard, next state, terminal outcome or `ErrorCode` | Use named union or enum states. Cover every state/event pair, including rejection and recovery. Encode draft states explicitly and name terminal errors. |
| Single-Source-of-Truth Bounds | Field and mode, `LegalRange`, `EngineSafeModdedRange`, `StorageCeiling`, authoritative source, typed `ErrorCode`, consumers | Define each bound and policy in one authoritative source. Derive frontend and backend representations from it and keep error codes synchronized across both. |
| Zero-Assumption Evidence | Game version, field and byte or bit range, RVA/table/capture reference, decoded meaning, unknown-field outcome | Account for every touched binary offset, descriptor byte, flag bit, and archive table. Record evidence for zero values and fail closed on unknown semantics. |
| Community PR Player-Experience Parity | Contributor's tested scenario, intended visible label/group/filter, integrated result, locale and evidence | Verify every player-visible label, grouping, and filter against the contributor's tested UX. Resolve internal IDs and placeholders before display. |

## Review blockers

Astra and human reviewers must mark each of these findings as **BLOCKER**.

1. Business-rule validation calls `HostError::invalid_request()`. Reserve that error for envelope or schema decoding. Business rules require domain-typed error codes mapped in `en-US`, `zh-CN`, and `ja-JP`.
2. Frontend and backend constants or policies diverge, or draft state is encoded in independent boolean flags.
3. A touched native struct or descriptor contains an unverified default-zero field.
4. Player-facing output exposes a raw internal ID, numeric group index, or untranslated fallback string.

## Fast iteration CI policy

Static contract gates must run in under 500 ms in the fast Node/static lanes. Run [`apps/desktop/tests/explicit-contracts-gate.test.ts`](../../apps/desktop/tests/explicit-contracts-gate.test.ts) directly for focused checks. Keep these gates independent of Rust builds and browser reruns for small edits. Existing full-profile CI requirements still apply.
