# nioh3-domain

Standard-library-only Rust port of deterministic Nioh 3 domain semantics. The
first slices cover PC v2.01 enemy-state RNG, typed enemy/roster/context records,
Wraith trial diagnostics, and seed-level preview generation.

## Layout

- `src/rng.rs` - parent LCG, MT19937, binary32 rounding and `cvtt` truncation,
  `lottery_10000`, the 0x20-byte configuration-row threshold, forward
  `native_shuffle` (generic over the element type), `affine`, and `state_after`.
- `examples/rng_vectors.rs` - TSV emitter for the cross-language parity gate.
  It owns the configuration-row builder because that exists only to manufacture
  vectors; the library reads captured rows.
- `src/{enemy,context,roster,wraith,preview}.rs` - typed generation records,
  context binding, rosters, Wraith trials, and seed-level preview.

`preview::generate_enemy_preview` is the seed-level library entry point. It
rejects unsupported non-zero selectors; explicit roster construction remains
available for research and is not product wiring.

The sibling `nioh3-data` crate loads the shipped native resources.

## Commands

```powershell
cargo test --locked --offline --manifest-path crates/nioh3-domain/Cargo.toml
cargo test --locked --offline --manifest-path crates/nioh3-data/Cargo.toml
```

## Grace Seeker

`grace_seeker::predict` returns each distinct equipment state once. The
cycle index counts from zero, including the starting grace. The initial roll
can differ from a later roll of the same grace, so a repeated effect ID
alone does not establish a cycle.

`grace_seeker::search::search` uses breadth-first search with unit costs.
All ordinary slots start protected. The caller may permit replacements
using the zero-based physical slot indices. The protected save worker
converts `replace_mask` bits into those permissions and intersects them with
the editable slots. A zero target requests a preview. A successful empty
route means the item already has the requested grace. A step or state limit
does not prove the target is unreachable. Unknown armor family cap mappings
and unresolved fixed effects fail closed instead of assuming unrestricted
capacity. The single highest unsigned-cast value per group is retained as
an explicit model assumption.

Run the focused checks from the repository root. The UI check uses the
real React component and operation controller with synthetic responses.
It needs the npm dependencies and a Playwright Chromium installation.

```sh
cargo test --locked --manifest-path crates/nioh3-domain/Cargo.toml grace_seeker
cargo test --locked --manifest-path crates/nioh3-protected/Cargo.toml save_app::grace_search
node apps/workshop/verify-grace-seeker.mjs
```

## Boundaries

- Numeric semantics only: no file, process, memory, network, or game access,
  and no third-party dependencies.
- RNG event bookkeeping is not modelled: no returned value depends on it.
- Passing tests are not game, save, persistence, or UI acceptance.
- The protected worker owns the save and resource access for Grace Seeker.
  The domain module operates on the supplied records and tables only.
