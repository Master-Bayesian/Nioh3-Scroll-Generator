# Seed backend and committed-window contract

- `Init` / `Select`: `SeedBackendPreference::from_environment`, `SeedBackendPreference::select`, and `Accelerator::selected_backend`. Auto prefers usable CUDA, then the verified DirectCompute seed helper. An explicit backend preference cannot silently select another GPU backend. Only the operation-scoped `ExecutionPolicy::AllowBulkCpu` permits bulk CPU.
- `Dispatch` / `Decide`: one bounded native window in `SearchBackend::collect_page_filtered`. DirectCompute limits its window to one million trials and uses 65,536-item GPU dispatches; auxiliary execution compacts natural seeds first.
- `Publish`: verify every returned seed/cursor, apply the existing certified acceptance, recount an exact prefix when a page fills, then commit the page cursor. Output overflow and GPU failures return errors before a cursor is committed.
- `Cancel` / `Resume`: retain the last decided prefix and resume from its exclusive cursor; cancellation does not commit an unfinished GPU window.
- `Failure`: a device, shader, ABI, artifact identity or capacity failure cannot publish partial output. The automatic explicit-CPU fallback may re-decide the same uncommitted window; strict GPU never authorizes bulk CPU.

The qualified PC3 collector uses the same selection and cursor contract:

- `Select`: `Factory::gpu_route` checks CUDA before DirectCompute in Auto and prefers fused evaluation for the selected GPU when available. For a single R4 primary, DirectCompute prefers the dedicated GPU pivot with exact replay. It keeps the fused path when that pivot backend is unavailable. Forced DirectCompute refuses CPU fallback. The compiled plan identity binds continuation before execution route selection.
- `Dispatch` / `Overflow`: `Selected::dispatch` and `Capacity::after_overflow` discard overflow output. A count up to 4,096 permits one retry of the identical window. An initial count above that limit selects the lower half at the original capacity. Repeated or contradictory counts fail without advancing the committed cursor.
- `EvaluationFault` / `RetryR4` cover recovery of an undecided DirectCompute window. `Scan::recover_evaluation_fault` records the fault and replays its CPU witness. Natural and R4Primary use the existing DirectSeed collector. PrimaryPivot uses the pinned preimage helper. An invalid witness, CUDA fault or retry failure cannot select another adapter or commit the cursor.
- `DecideRetry` maps to `Scan::collect_legacy_fallback`. It checks ordered pivot candidates by exact Rust materialization. A successful retry switches the job to `Route::DirectComputeLegacyFallback`, retaining its device, query, plan and cursor rules.
- `Decide` / `Publish`: `Capacity::validate_completion` checks the complete hit count, and `Decided::publish` commits the replay-verified prefix. The R4 CPU fallback and fused replay use the same primary pivot gate. `verify::replay` composes a block of hits on several threads, but only the calling thread decides them, in trial order. The accepted prefix, cursor and first error equal a sequential replay.
- `Cancel` during `Decide` is observed between blocks. `SearchBatch::verified` hands the composed candidates to the job, which composes them again only when a registered Grace map applies.
- `Cancel` / `Resume`: cancellation drops an uncommitted dispatch. Resume begins at the last published cursor with the same qualified plan identity.

## PC 3.x dispatch and device lifetime

[SeedDispatch](SeedDispatch.tla) models two window sizes, one job replacement,
a reusable device and a per-device projection capability. The existing
[SeedSearch](SeedSearch.tla) model owns cancellation and committed cursors.

| Transition and invariant | Implementation | Fault |
| --- | --- | --- |
| Allocate, AllocationFailure, Ready, CompleteCache | Pc3D3DDevice::ensure_fixed keeps newly allocated buffers, views and staging local until all allocations succeed. A failed attempt is retryable on the same device | cache-partial |
| Ready, QualifiedProjection | Device::supports_full_projection and Plan::compile_for_device gate full R3/R4/R5 projection. Older capabilities use the compatible route and exact replay | use-legacy-projection |
| Select, Split, SmallerPrefix | Capacity::after_overflow discards excess output and halves its undecided prefix. The reduced model abstracts the one count-sized retry for smaller capacities | reuse-overflow |
| Abort, Publish, NewJob, LocalEstimate | WindowSize belongs to the job's fused route. A cancelled or failed window cannot publish a size hint to the next job | inherit-density |

The initial span is 4,096 trials for potentially dense queries. A single R4
primary on a fused route starts at the backend budget. These scheduling hints
never change the committed interval. Unexpected overflow splits the undecided
interval at the same cursor and no output is truncated.
After a complete, replay-checked dispatch, the measured density estimates
the next span for a half-full result buffer. Each submitted span is bounded by
the remaining page and the selected backend (CUDA 262,144 trials, DirectCompute
16,384 trials). DirectCompute also partitions raw ABI calls into at most 16,384
enumerated trials or 1,024 explicit filter seeds per shader dispatch, keeping
original offsets and counts across subranges. A tail below 4,096 trials does
not change the estimate. The last
accepted trial remains the exclusive resume point when the result list fills.
The device's full window limit is a ceiling for page scheduling.

Run `tools/check_models.ps1 -Model SeedSearch,SeedDispatch` and require the
named negative controls. For real differential tests, set
`NIOH3_PC30001_EXECUTABLE` to the installed executable,
`NIOH3_PC3_DIFF_COUNT` to a positive sample size and `NIOH3_SEED_BACKEND` to
`cuda` or `directcompute`. Run the worker library tests filtered to
`pc3_gpu_fused_differential` with one test thread. Check the forced backend
and the nonempty accepted and rejected sets for each projected grade.
The R4 sparse partition test compares ordered hits and exact pivot counts
with a CPU replay. Set `NIOH3_PC3_TIMINGS=1` to time six fixed widths and
the original 4,096-trial probe followed by the remainder (width zero).

`CpuRequiresOptIn`, `CursorIsCommitted`, `PublishedPrefix`, `PublishedOnce`, and `GpuHasCapability` name the implementation boundaries. The normal configuration must pass. The CPU-fault configuration deliberately removes CPU authorization and must violate `CpuRequiresOptIn`; the cursor-fault configuration advances an undecided checkpoint and must violate `CursorIsCommitted`. `RecoveryUsesDirectCompute` binds recovery to the selected GPU, and advancing the cursor before recovery completes must violate `CursorIsCommitted`. These finite protocol checks supplement the actual CPU/CUDA/NVIDIA/AMD worker and packaged E2E artifacts; they do not certify shader arithmetic or game legality.
