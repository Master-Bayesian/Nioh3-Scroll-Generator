# Engineering discipline

Apply these rules to implementation, review and acceptance. The repository keeps the core practices of `$poteto-mode` usable without an installed agent skill.

## Design the boundary first

- Write down the input shape, owner, identity and observable result before adding logic. Fix the cause with the smallest change that preserves supported behavior. Turn a repeated review finding into a type, validator, test or automated check.
- Give every lifecycle a finite set of named states, events and terminal outcomes. Match each variant explicitly in Rust and TypeScript. Avoid a catch-all that silently handles a future state. Name the guard, owner and side effect of each transition, including cancellation, retry, fallback and unknown outcomes.
- Validate external data once at the boundary. Refuse ambiguous versions, mismatched executable hashes, incompatible layouts, stale plans and missing consent. Never substitute another version's tables, profile or replay result. A cached preference cannot grant permission for a pending live write.
- Load game resources from the verified local installation. Keep copyrighted game binaries, extracted tables and private saves out of Git and release payloads. Keep build outputs and test scratch files under the external build root. Use the shared Cargo target and the prepared PowerShell Python runner.

## Verify state changes

Map each TLA+ action and invariant to the corresponding implementation symbols in the model README. Update both sides when a guard changes. State the abstraction boundary and check reachable successful outcomes in the product tests.

Run `./tools/check_models.ps1 -Model PcSaveAdmission` for the focused check, then run every affected model. The valid configuration must exit 0 with no TLC error. Give each invariant an adjacent `.negative.json` control that disables the relevant guard. Each fault must exit 12 and violate the exact named invariant. A parser error, unrelated counterexample or timeout fails the check. Retain configurations and logs. See [PC save and live admission](../../spec/pc_save_admission/README.md).

## Make acceptance falsifiable

- Test behavior through the public boundary. Pair a valid case with a refusal that changes one input. Check the actual returned identity, bytes, state or error. Derive expected values independently of the implementation under test.
- Assert the collection size before iterating. For a legitimately empty case, name the case and assert emptiness explicitly. Count completed roles and compare them with the expected set. A passing command with no matching tests provides no coverage.
- Set `NIOH3_REQUIRE_PC30001_TESTS=1` for PC 3.00.01 acceptance. Supply `NIOH3_PC30001_EXECUTABLE`, `NIOH3_RUST_SEARCH_WORKER`, `NIOH3_RUST_PROTECTED_WORKER` and the private B1 proof file. Missing prerequisites must fail the corresponding test. Optional local checks must disclose omitted inputs.
- Record the exact artifact, configuration, counts, failures and remaining uncertainty. Label offline replay, synthetic save and fake runtime evidence separately. Test packaged UI behavior in the actual WebView2 window with an isolated profile and disposable save copies. Only a separately authorized live-game test can establish write, readback and save/reload persistence.

## Run the applicable gates

- Follow the [Explicit Contracts Engineering Gate](EXPLICIT_CONTRACTS_GATE.md) for domain boundaries, edit modes, wire contracts, native structs or descriptors, and community PR integration.
- Run `npm run typecheck`, `npm run lint`, `npm test` and `npm run check:quality`. The last command exercises valid, faulty and disabled-rule controls. Check localized UI with `node tools/audit_v2_ui_locales.mjs`.
- Run `cargo clippy --all-targets -- -D warnings` and the affected tests for each changed crate. Include the `test-fake` profile where supported. Verify the actual worker processes and framed responses when a protocol changes.
- Run `./tools/run_python_tests.ps1 -ScriptPath tools/audit_documentation.py` for documentation changes. Pass `-Python` with the prepared interpreter when needed. Keep reproducible evidence under the external `deliverables/` tree.

See [quality controls](../../spec/QUALITY_CONTROLS.md) for the executable checks.
