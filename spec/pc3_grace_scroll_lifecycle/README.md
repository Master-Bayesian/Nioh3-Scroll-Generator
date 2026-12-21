# PC 3.0.2.0 Grace role and scroll lifecycle model

Finite-state TLA+ abstraction complementing the exhaustive Python BFS explorer
in [research/pc3_double_grace_state_machine.py](../../research/pc3_double_grace_state_machine.py)
and the full forensic report in
[double-grace-and-lifecycle-audit.md](../../docs/knowledge/versions/pc-v3.00.02/double-grace-and-lifecycle-audit.md).

## Action-to-RVA mapping (PC 3.0.2.0 unless noted)

| TLA+ Action | Native RVA(s) | Key rule |
| --- | --- | --- |
| `ManualDefile` / `RandomDefile` | `0x1EE44A0` / `0x2505AA8` | Manual sets bits `10+30`; random/constructed (`0x34762C`) sets bit `10` only. |
| `ShuraPurify` / `ShuraCleanup` | `0x1EE400C` / `0x1EE43EC` | Append path `0x1EE4195` calls `0x202846` 7-slot `+0x0E & 0x02` guard (absent at PC `2.02` `0x5581A5`). |
| `PenanceDeposit` / `StageUp` / `Claim` / `Cancel` | `0x241FA60`, `0x241F65C`, `0x240FCAC`, `0x23F9800` | Escrow roundtrip `D'=D, E'=E&0x6F` preserves Grace (`0x02`), Set (`0x01`), Star (`0x04`), lock (`0x40`). |
| `EditorPatchGrace` | `patch_equipment` / `gear_patch` | Baseline syncs `+0x0E & 0x02`; fault models leaving an ordinary/empty slot unmarked. |
| `ScrollMergeR4ToR5` | `0x236F2F4` → `0x25013A4` | `0x25014B7` gates replacement to `old == 3`; `R4 -> R5` leaves `ID 1` stuck. Fault enters `0x25014ED`. |
| `ScrollEye` | `0x236F0D8` → `0x250062C` | Models `rev2` empty-pool R5 writeback keeping `ID 1`, and `rev1` R5→R4 downgrade clamp. |
| `ScrollAddRevision` | `0x236F064` → `0x2500430` | Adds up to 6 slots at R4 and 7 slots at R5. |
| `ScrollLoadNormalizeFalse` | `0x23E9E64` → `0x250000C` | When `0x58129C(9)` is false, clamps R5→R4 without removing slot 7. |
| `ScrollMigrationA` | `0x1148120` | One-shot R4 `ID 1` → marked Grace conversion. |

## Invariants and negative controls

- `NoUnmarkedGrace`: `unmarkedGrace = 0` (fault: `unsynced-editor-patch`).
- `NoDoubleGrace`: `markedGrace + unmarkedGrace <= 1` (fault: `missing-seven-slot-guard`).
- `NoGraceAndId1`: `~(kind = "scroll" /\ (markedGrace + unmarkedGrace) > 0 /\ hasId1)` (fault: `r4-merge-grace-append`).

## Verification command

```powershell
./tools/check_models.ps1 -Model Pc3GraceScrollLifecycle
```

## Scope boundary

Passing TLC proves the named invariants hold inside this finite abstraction.
It does not exclude unbound native features (`Big Sudama`, `0x244D584`), PS5
differences, indirect calls, memory corruption, or historical PC `2.02`
cycle-4 entitlement reachability.
