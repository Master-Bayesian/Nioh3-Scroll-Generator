# Running game compatibility

An installation badge describes the selected game directory. It cannot identify a running process. Check the compatibility dialog for the actual unavailable features. Other panels can still run their own checks. When a read fails, export feedback from the message or Settings.

| Operation | Evidence before use | Additional evidence for changes |
| --- | --- | --- |
| Offline search, save editing | Supported resource context or the operation's own compatible format | Selected save, reviewed plan and snapshot, verified backup and write receipt where applicable |
| Character, item counts, live scroll editing | Supported version and operation-specific data | Matching process, reviewed snapshot and the operation's mutation protocol |
| Live equipment and scroll addition | Supported version, operation-specific preflight and applicable compatibility consent | Verified checkpoint, same process and request identity, reviewed plan, observed result and receipt |
| Prestige, player resources | Layout for PC 2.0.2.0, 3.0.2.0 or 3.1.1.0, followed by the module's own code signature and structure checks | Same process identity, current owner, reviewed values and existing backup and readback rules. A program file that differs from the reference also needs compatibility consent |
| Title progress, Shura Jade | Layout for PC 3.0.2.0 or 3.1.1.0, followed by the module's own code signature and structure checks | The approved process identity, compatibility consent for a differing program file and each operation's existing checks, including ownership and status recovery |
| Skill capacity markers | Exact executable for PC 3.0.2.0 or 3.1.1.0 followed by module-specific checks | The same binding and the operation's existing checks |
| Native generation, temporary and challenge overrides | Individual version flags in `compatibility::feature_flags` | Applicable consent and operation-specific safeguards |

`PlayerBuild::for_version` selects a candidate layout and `PlayerBuild::check` also requires the reference program file. `BoundFeature` supplies both the compatibility report and required read or change binding. Since PR #92, a supported version with a different program file can attempt Player Editor reads. The module's signature and structure checks still decide whether the read succeeds. Changes additionally need the same process-bound consent and verified backup as equipment editing, and a changed process identity withdraws that consent. An unregistered version has no layout. A read can use fixed offsets before its first structural check. A successful read never issues mutation consent. Status and recovery keep their independent authority.

## Feedback

| Reported phase | Meaning |
| --- | --- |
| `version` | No binding for this feature and version. A verified PC 2 executable can lack a PC 3 capability. |
| `binary_identity` | A layout exists for this version and the running file differs from its reference. |
| `verify` | Prestige reached data verification on a matched program and its signature check failed. |

Only a producer with the running identity can emit this evidence. The desktop projects a recognized code, origin, phase, four-part version and reference-match boolean. A generic unsupported code alone is inconclusive. Paths, process IDs, hashes, arbitrary details and ambiguous envelopes are excluded from this projection. An outstanding change keeps priority over ordinary read errors.

## Evidence

See `compatibility.rs`, `compatibility_policy.rs`, `invoke-with-diagnostics.test.ts`, the native support-log tests, `verify-runtime-compatibility.mjs`, `verify-v0826-player-resources.mjs` and `skill-capacity.test.ts`. These exercise exact and mismatched inputs, independent availability, redaction and three-language diagnostics. Issue #85 did not contain enough evidence to identify the original reader failure. The clan and Glory change in #83 is separate. Real-game writes and persistence remain outside these tests.
