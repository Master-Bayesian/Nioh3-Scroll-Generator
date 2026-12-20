# Seed backend and committed-window contract

- `Init` / `Select`: `SeedBackendPreference::from_environment`, `SeedBackendPreference::select`, and `Accelerator::selected_backend`. Auto prefers usable CUDA, then the verified DirectCompute seed helper. An explicit backend preference cannot silently select another GPU backend. Only the operation-scoped `ExecutionPolicy::AllowBulkCpu` permits bulk CPU.
- `Dispatch` / `Decide`: one bounded native window in `SearchBackend::collect_page_filtered`. DirectCompute limits its window to one million trials and uses 65,536-item GPU dispatches; auxiliary execution compacts natural seeds first.
- `Publish`: verify every returned seed/cursor, apply the existing certified acceptance, recount an exact prefix when a page fills, then commit the page cursor. Output overflow and GPU failures return errors before a cursor is committed.
- `Cancel` / `Resume`: retain the last decided prefix and resume from its exclusive cursor; cancellation does not commit an unfinished GPU window.
- `Failure`: a device, shader, ABI, artifact identity or capacity failure cannot publish partial output. The automatic explicit-CPU fallback may re-decide the same uncommitted window; strict GPU never authorizes bulk CPU.

The qualified PC3 collector uses the same selection and cursor contract:

- `Select`: `Factory::gpu_route` checks CUDA before DirectCompute in Auto and prefers fused evaluation for the selected GPU when available. Forced DirectCompute refuses CPU fallback. The compiled plan identity binds continuation before execution route selection.
- `Dispatch` / `Overflow`: `Selected::dispatch` and `Capacity::after_overflow` discard overflow output. A count up to 4,096 permits one retry of the identical window. An initial count above that limit selects the lower half at the original capacity. Repeated or contradictory counts fail without advancing the committed cursor.
- `EvaluationFault` / `RetryR4`: `Scan::recover_evaluation_fault` records the fault and checks its CPU witness. Only a qualified DirectCompute R4 primary pivot can retry, once over the same undecided window with the legacy DirectCompute export. CPU witness failure and retry failure preserve the committed cursor.
- `DecideRetry`: `Scan::collect_legacy_r4` validates the ordered pivot candidates and applies exact Rust materialization. After a successful retry, `Route::DirectComputeR4Fallback` keeps subsequent windows of the job on the same GPU pivot. The plan, continuation identity and cursor rules apply throughout.
- `Decide` / `Publish`: `Capacity::validate_completion` checks the complete hit count, and `Decided::publish` commits the replay-verified prefix. The R4 CPU fallback and fused replay use the same primary pivot gate.
- `Cancel` / `Resume`: cancellation drops an uncommitted dispatch. Resume begins at the last published cursor with the same qualified plan identity.

`CpuRequiresOptIn`, `CursorIsCommitted`, `PublishedPrefix`, `PublishedOnce`, and `GpuHasCapability` name the implementation boundaries. The normal configuration must pass. The CPU-fault configuration deliberately removes CPU authorization and must violate `CpuRequiresOptIn`; the cursor-fault configuration advances an undecided checkpoint and must violate `CursorIsCommitted`. `RecoveryUsesDirectCompute` binds recovery to the selected GPU, and advancing the cursor before recovery completes must violate `CursorIsCommitted`. These finite protocol checks supplement the actual CPU/CUDA/NVIDIA/AMD worker and packaged E2E artifacts; they do not certify shader arithmetic or game legality.
