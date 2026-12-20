# PC3 held equipment lifecycle model

`adjudicate` checks slot identity before a birth or post-acquisition route can
supply a witness. `SlotIdentityIntegrity` accounts for the three identity
observations in the model. A canonical empty entry contributes no constraint.
An unresolved Storehouse tail contributes an open representation constraint.

`EquipmentState::value_findings` evaluates every occupied entry with the same
`ValueLevelLane`. Two abstract entries suffice to exercise intersection and the
mixed-lane fault. Rust checks all seven physical slots and the PC3 numeric table.

`core_stars` models the saved evidence for a Shrine transition. Its full Rust
guards include effect, weight, rarity, roll and record constraints. The model
abstracts these to eligibility and distinguishes a zero counter. `count_route`
supplies the fresh, conditional append, or invalid shape. Rust tests additionally
exercise descriptor identity and ordering, defilement encoding, and fixed roles.

Run the finite model with `tools/check_models.ps1 -Model Pc3EquipmentLifecycle`.
The declared fault tests the invariant against independent per-slot value lanes.


## Read-only acceptance

Set `NIOH3_PC30001_EXECUTABLE` to a supported game executable. Set
`NIOH3_PC3_MASKED_APPENDIX` to the external feedback document containing
the 90 masked Appendix C records. Set `NIOH3_PC3_AUDIT_DIR` to a directory
containing `set1_SAVEDATA.dec` and `set2_SAVEDATA.dec`. The tests read the
plaintext records directly and print only aggregate counts. The inputs stay
outside the checkout.

```powershell
cargo test --manifest-path crates/nioh3-protected/Cargo.toml --lib pc30001:: -- --nocapture
```

The corpus validates held-state compatibility. The exact offer history and
unresolved native writers remain open.
