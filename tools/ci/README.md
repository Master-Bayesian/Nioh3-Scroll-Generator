# Full CI scheduling with affected-selection shadow comparison

The `Tests` workflow is the single normal entry point: PRs, main pushes,
merge groups and manual dispatch. Feature-branch pushes no longer run a second
copy beside the PR workflow. The old frontend workflow is incorporated here.
Release preparation/promotion is unchanged.

## Execution and coverage

- `plan.mjs` discovers every Node test, formal model/control and required normal
  suite, then uses `timings.json` for deterministic longest-first balancing.
  Recorded suite costs and proportional bootstrap estimates are labelled.
- The reference is always `Full`. Nine Rust manifests receive tests and
  Clippy/format checks, including the launcher. Original feature combinations,
  workshop export verification, Python packaging/native provenance and actual
  read-only-worker UI acceptance remain required.
- Generation verification precedes immutable frontend build artifacts. Static
  checks, model shards and tests run independently where prerequisites permit.
  Required UI locales and assertions remain; text-fit/expanded/hell cases split
  by the original three locales. Other production-component suites remain whole.
- `shadow.mjs` follows transitive TypeScript-resolved literal imports and
  conservative browser/filesystem inputs. Global/non-imported, structural,
  unknown, unresolved and missing-history changes select Full. This initial
  graph is deliberately conservative; it does not prune any reference tests.
- PR/manual shadow cases actually execute, then compare against the full
  reference. Main/merge-group are FullOnly; this is an explicit event decision,
  not a missing shadow accepted as a pass.
- `gate.mjs` always verifies source/plan/invocation identity, exact unique case
  assignments, complete current reports and evidence hashes. Missing, failed,
  cancelled, stale or altered results fail. Empty assigned shards are recorded
  as NotApplicable rather than test passes.

The `rust-test:save` and `rust-test:protected` tasks pass
`profile.test.package.<dep>.opt-level=2` for `nioh3-save`, `nioh3-domain`,
`nioh3-pc30001`, `nioh3-data`, `nioh3-worker`, `sha2`, `flate2`, and
`miniz_oxide` to `cargo test`. Root crates keep default `opt-level=0` with full
`debug_assertions` and overflow checks. On `seeded_replay_audit` alone, adding
the extra hot dependencies cut runtime from `247.54 s` to `158.47 s` (`-36%`).
These tasks use the existing Cargo cache policy and
the complete test inventory. The [Windows cold/warm benchmark](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/44831602263)
and the [full PR validation](https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/actions/runs/44831331523)
record the original `nioh3-save` evidence for the protected task.

## Commands

Use Node 24 and locked project dependencies. For native tasks also select the
pinned Rust toolchain and `NIOH3_PYTHON` prepared interpreter. Set the external
`NIOH3_BUILD_ROOT`, `CARGO_TARGET_DIR`, `TEMP` and `TMP` first. Keep each output
root unique. Commands run from a clean committed checkout:

```powershell
node tools/ci/plan.mjs --out <plan-directory>
node tools/ci/shadow.mjs --plan <plan-directory>/plan.json --out <shadow-directory>
node tools/ci/run.mjs --plan <plan-directory>/plan.json --group frontend-1 --out <fresh-shard-directory>
node tools/ci/gate.mjs --plan <plan-directory>/plan.json --reports <downloaded-reference-and-shadow-artifacts> --shadow <shadow-directory>/shadow.json --out <gate-directory>
```

The frontend build group produces `bundle/workshop.json` and `workshop.html`.
Set `NIOH3_CI_WORKSHOP_BUNDLE` to the verified manifest for UI groups. It binds
the source inputs and actual HTML bytes; consumers do not rebuild shared paths.

The frontend build also uploads the installed Windows `node_modules` once per
run attempt. Full and shadow browser shards verify the source, package and lock
hashes, Node/npm and runtime ABI, and TAR hash before installing the staged
archive. An unavailable or rejected artifact selects the locked `npm ci` path
and logs the reason. Chromium preparation and the full and shadow gates still
run after either dependency path.

The frontend build computes the independent shadow plan from the sealed plan
using its installed TypeScript dependencies. The `static-2` job runs the
`ci-1` orchestration acceptance with its own receipt. Browser shards can start
as soon as their build and plan outputs are ready. The final gate still
requires all normal receipts, including `ci-1`, and the applicable shadow run.

`run.mjs --task <id>` is an explicit diagnostic profile for one case. Its receipt
cannot satisfy a reference or shadow group. Use it to reproduce a selected test,
not to claim full CI coverage.

Run the real orchestration CLI E2E and formal controls:

```powershell
node tools/ci/verify-ci-e2e.mjs --out <fresh-owned-fixture-directory>
./tools/check_models.ps1 -Model CIValidation -Evidence <fresh-model-evidence>
```

The E2E uses an owned Git repository, real Node assertions and deliberate
artifact faults. Its controlled aggregate receipts are not Cargo/browser/model
product acceptance. The normal workflow separately executes those real suites.

Artifacts use a run-attempt namespace and plans bind the invocation. Retry the
whole workflow or dispatch a new full run; do not combine old successful shards
with a failed-jobs-only attempt. Failure evidence remains in its original attempt.
Input identities use clean committed Git blobs under `.gitattributes`, allowing
LF/CRLF text checkouts to audit the same reports. Dirty source and changes to
byte-sensitive inputs are still rejected; actual evidence files keep SHA-256
byte checks. The orchestration E2E exercises both boundaries.

After a completed CI run, record actual wall/setup/shadow costs with:

```powershell
node tools/ci/measure.mjs --run <run-id> --baseline <baseline-summary.json> --out <fresh-comparison-directory>
```

The final artifact includes actual per-case `timings.json`. Review successful
compatible samples before updating the committed timing map. Failed/timeout
durations are not cheap successful timing samples. A single run establishes an
observation, not a p50/p95 promise.

The authoritative policy is
[`skills/nioh3-ci-quality/references/ci-policy.md`](../../skills/nioh3-ci-quality/references/ci-policy.md).
Affected pruning is still disabled and needs a separate acceptance decision.
