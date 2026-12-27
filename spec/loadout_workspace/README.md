# Loadout selection and draft persistence

The selection, its detail and the persisted draft list have different lifetimes.
The model checks one active row, one preset, one draft, one pending detail and a
single edit. The edit can be retried indefinitely. It models observed storage
changes and readback, not transactional isolation across concurrent processes.

| Action | Implementation | Invariant |
| --- | --- | --- |
| ReadPreset, DetailReply | LoadoutPanel.selectSourceItem clears the old preset and checks its generation and key. readDetail verifies the returned selection, origin and displayed level. | IgnoreStaleReply |
| SelectDraft, DeleteDraft, Export | choose invalidates an outstanding preset read. selectedDetail returns only the active or matching preset. Raw drafts hydrate separately. JSON, filename, full and item codes use that selection. | ExportMatchesSelection |
| Edit, Save, ReadBack | LoadoutDrafts.edit, save and retry distinguish a denied read from an empty list, retain the old raw value on damage and read back the new representation. An observed external change blocks overwrite. | ConfirmedPersistence, NoLostUpdate, PriorRowsSurvive |
| Remount | openLoadouts keeps the failed shelf in the current window. The user can still edit, export and retry. | PreserveUnsaved |
| Exit | review-departure checks the pending version before closing or applying an update. useCloseReview also mirrors it to native close. | GuardUnsavedExit |

Run `tools/check_models.ps1 -Model LoadoutWorkspace` with its seven negative
fixtures. The cache unit tests use a local memory store. The browser acceptance
uses delayed replies, fresh mounts, blocked writes and a clean retry followed by
a new page load. No model or browser fixture writes a retail save.
