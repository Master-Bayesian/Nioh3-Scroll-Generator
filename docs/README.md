# Documentation guide

`docs/` holds the repository's public documentation.

- [Engineering discipline](engineering/ENGINEERING_DISCIPLINE.md) covers state models, validation and acceptance evidence.
- [Product feature catalog](product/FEATURES.md) records shipped user-visible
  behavior, safety boundaries, and implementation anchors. Version records live
  under `product/releases/`.
- `knowledge/versions/` holds reverse-engineering and acceptance records scoped
  to one game executable. Each version gets its own directory; an older
  version's records are never rewritten into a newer version's truth.
  - **Current PC 3.x (DLC2):**
    - [PC v3.00.01 (`3.0.1.0`)](knowledge/versions/pc-v3.00.01/README.md) — DLC2 baseline, offline parity, GPU ABI v3 search, and evidence limits.
    - [PC v3.00.02 (`3.0.2.0`)](knowledge/versions/pc-v3.00.02/README.md) — shifted runtime offsets, live-write matrix, postcheck forensics, and remaining acceptance boundaries.
  - **Historical PC 2.x (pre-DLC2):**
    - [PC v2.00.02](knowledge/versions/pc-v2.00.02/README.md)
    - [PC v2.01 (`2.0.1.0`)](knowledge/versions/pc-v2.01/README.md)
    - [PC v2.02 (`2.0.2.0`)](knowledge/versions/pc-v2.02/README.md)

## Maintenance rules

- Keep conclusions version-, evidence-, and scope-qualified. Automated and
  synthetic checks are bounded evidence, not a claim of live-game or player
  acceptance.
- Run `./tools/run_python_tests.ps1 -ScriptPath tools/audit_documentation.py` after documentation link changes.
  The audit is offline and checks local Markdown targets.
