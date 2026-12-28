# Nioh 3 PC 3.01.01 combat research

[Mechanism index](../../docs/knowledge/versions/pc-v3.01.01/combat-research.md) · [Porting checklist](../../docs/knowledge/versions/pc-v3.01.01/optimizer-port.md) · [Evidence](../../docs/knowledge/versions/pc-v3.01.01/combat-evidence.json) · [Finite inventory](../../docs/knowledge/versions/pc-v3.01.01/finite-loadouts.md)

The public tests answer two questions. Did the scorer reproduce the ordered damage for each choice? Did the solver preserve the best eligible choices, including every tie and a case with no solution? The accompanying research programs trace the underlying inputs and calculations for executable 3.1.1.0, Steam build 27649325.

## Run the public controls

From the repository root, use PowerShell 7. This check requires no installation of Nioh 3, Python, Rust or a save.

```powershell
$tools = './research/pc30101_combat/tools'
& "$tools/Test-KnowledgePackage.ps1"
```

It verifies the version, input and result hashes and checks 12 source records. An independent PowerShell implementation reconstructs the selected slots, sums 37,536 Water Sword contacts, ranks 17 objectives and checks 12 Grace contrasts over 612 contacts. The comparison self-test checks order independence and rejects seven score faults and six decision faults.

| Fixed inventory | First hit | Accepted hits | Total |
| --- | ---: | ---: | ---: |
| Allocation 0, mask 31, Yang pair 1 or 4 | **891** | 48 | 38,230 |
| Allocation 1, same mask and pair | 882 | 52 | **40,973** |

The best opening loses 2,743 damage on the full paid route. At a defense floor of 4,700 the best eligible total is 40,814. With 4,711 defense required, no choice qualifies. The [three neutral katana objectives](../../test_fixtures/pc30101_combat/overall-contacts.json) add another 1,152 contacts. The [weight comparison](../../test_fixtures/pc30101_combat/compare-stock.json) covers 5,151 triples and a separate counterexample to a restricted shortlist.

### Check another scorer

1. Read the [case selectors](../../test_fixtures/pc30101_combat/optimizer-inputs.csv) and [contract](../../test_fixtures/pc30101_combat/optimizer-regression.json). Keys are allocation, armor mask and ordered Yang pair. Each mask selects five physical pieces. Keep both pages and all six occupied Yin slots fixed. The ordered selection of 20 records determines the projection digest. Different allocations can have the same projection.
2. Produce a CSV with the header from [the answers](../../test_fixtures/pc30101_combat/optimizer-answers.csv). Use integer damage and space-separated hit lists. The main and control rosters are separate. Write a JSON object with a `decisions` array. For each query provide `column`, `min_defense` or `weights`, `eligible`, `best` and `ties`. For an empty set, use zero eligible, null best and an empty ties array. Katana scores are unnormalized weighted sums.
3. Compare the two files. Omitting `-Decisions` checks individual scores only. Reordering tied identities is allowed. Losing one of them is an error.

```powershell
& "$tools/Compare-Optimizer.ps1" -Actual ./candidate.csv -Decisions ./decisions.json
```

The included records describe generated equipment, synthetic cores, controlled combat states and their measured outcomes. Scores can be checked from the public data alone. Rebuilding the character from the original physical records requires the local regeneration below. A reference self-test does not certify a separate implementation, a real save, a packaged worker or a live encounter.

## Local reconstruction

[Invoke-CombatReplay.ps1](tools/Invoke-CombatReplay.ps1) lists the complete schedule without reading game data.

```powershell
& "$tools/Invoke-CombatReplay.ps1" -ListSteps
```

The 190 steps include two Rust phases and 188 Python invocations. The [input reader](tools/lab.py) checks the executable, archive identities and captured sections. [REA indexing](tools/rea_index.py) verifies existing read-only exports. [The emulator](tools/machine.py) interprets limited x64 ranges against constructed actors. The [inventory tests](tools/Invoke-InventoryFixtures.ps1) generate and read back choices in disposable editor fixtures. [The collector](tools/evidence.py) checks code and row identities before building the local evidence index. The [public projection](tools/public_evidence.py) replaces source data series with counts and digests.

Full regeneration needs the pinned private inputs used for the study. Keep them outside the checkout. No launcher downloads game data, attaches to a live process or needs a personal save. The reference environment used Python 3.12.14, Capstone 5.0.6, Unicorn 2.1.4, pefile 2023.2.7, PowerShell 7 and an offline Rust toolchain with cached dependencies.

| Environment variable | Absolute path required |
| --- | --- |
| `NIOH3_BUILD_ROOT` | Existing external build root. A dedicated `deliverables/pc30101-combat-replay/` subdirectory holds generated inputs, temp files, logs and the Cargo target. `DLC2_BUILD_ROOT` can select another external build root. |
| `DLC2_WC` | Clean editor source inputs at `9a6dcdf39733e44ef1a7061832dee6fbdcc5075b` with the matching test launcher. Use a separate worktree for this revision. |
| `DLC2_PYTHON` | Prepared interpreter accepted by that checkout's `tools/run_python_tests.ps1`. |
| `DLC2_GAMEROOT` | Matching local installation containing `Nioh3.exe` and the required archives. |
| `DLC2_ARCHIVE` | Current offline capture root containing `base`, `sections/manifest.json`, section files and the analysis-only carrier. |
| `DLC2_REA_ARCHIVE` | Local REA batch directory containing the numbered exports, `inspect-rea103`, and the historical `pc202-scoreboard.json` used by source checks. `-CheckCalibration` also requires its independent `records/` directory. |
| `DLC2_ARCH` | Prior research root with `dlc2-pc30001-port-20261216` and the accepted `v65-cpu-loadout-accepted` comparison package. |
| `DLC2_OLD` | Historical control root with `r16-native-buffs-20261019`, `event-graph-20261111`, `live-sustained-20261123` and `ki-write-live-20261113`. |
| `DLC2_OP` | Earlier optimizer sources and control fixtures. The [source check](tools/Get-ReplaySources.ps1) pins the two working files used for the migration comparison. |

Run each command in a separate shell to confine the test environment. The wrapper pins the original Python launcher, disables automatic pruning and places the Cargo target inside the isolated build area.

```powershell
pwsh -NoProfile -File ./research/pc30101_combat/tools/Invoke-CombatReplay.ps1
pwsh -NoProfile -File ./research/pc30101_combat/tools/Export-OptimizerCases.ps1 -CheckCalibration
```

After a failure, resume with `-From 'step name'` only when earlier inputs remain valid. Omit `-CheckCalibration` if the independent comparison files are unavailable. Keep the original `records/` and `logs/` in the external build area. The local export writes a separate `public/combat-evidence.json` for review. Recheck the version, links, scope and generated contents before committing an update.

The historical scoreboard, private capture and REA results identify the analytical inputs. The 144 historical scenario selectors have neutral controls. Their original peak, eligibility, timing and collision assumptions need independent evidence. No support flag, optimizer policy, product build or release is changed by these tools.
