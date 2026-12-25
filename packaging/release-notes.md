# Nioh 3 Studio v0.8.24

Download **Nioh3Studio-0.8.24-win-x64.exe**. Back up your save before editing.

- **Nioh 3 PC `3.1.1.0` support (`Steam buildid 27649325`, save revision `0x0301_0001`):** Full offline, save, GPU-accelerated scroll search, and live memory support—including Title Progress live editing on verified PC `3.1.1.0`—while preserving PC `3.0.2.0` compatibility.
- **Shura Blood Jade `merchant_spent` tracking (`0x23F034B1` / `O+0x5E7C`):** Displays Shura Merchant spending and computes the authoritative `available = count_a - paid - merchant_spent` balance consistently across save and live modes.
- **Save-mode Shrine Battle Preparation preset write:** Write a reviewed loadout into an empty Shrine preset slot (`0x7D6AB068`) with mandatory item locking inside one atomic backed-up transaction (binary-verified on PC `3.0.2.0`/`3.1.1.0` and save-commit/reload verified on real `0x0301_0001` saves; direct equipped-gear overwrite remains deferred).
- **Loadout import/export UX:** Equipment and Soul Cores whose exported source only had dirty derived slot markers now support clean rebuild with a dirty-marker notice during import review, and loadout export now opens a native Windows Save-As dialog with one-click Explorer highlight.
- **Soul Core two-star legality & crafting:** Legal Edit and Crafting now increment the reroll counter (`+0x0C`) and renormalize Soul Cores (`R2` 1-star and `R3–R5` 2-star), while audit strictly flags zero-reroll 2-star Soul Cores with self-explanatory root-cause reasons.
- **PC 3.x live parity & mismatch diagnostics:** Fixed cross-role PC 3.x `context_digest` parity (unblocking live scroll add and completion planning on PC `3.1.1.0`/`3.0.2.0`) and updated executable hash mismatch diagnostics to report exact PC 3.x version labels.

Local PC `3.1.1.0` offline, save-commit, and packaged outer-EXE WebView2 acceptance cover the verified paths recorded in `docs/product/releases/v0.8.24.md`. Direct equipped-gear overwrite remains deferred, Glory online-sync persistence remains unverified, and PC `2.0.2.0` live resource/prestige writes remain outside live acceptance. Back up your save, use supported game versions, and verify results in game.
