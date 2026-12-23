# Read ownership model

One role, four selection generations. Each number represents a distinct transport key and its subscriber. Equal-key subscribers are tested in the TypeScript queue tests. ChangeSource is effect cleanup and a new current guard, Start is ReadQueue.pump, Overload is its delayed retry after drain, Complete is the post-await guard and Fail is a rejected read. The model abstracts time, installed-table math and all mutations. Terminal and superseded reads may stutter.

Run TLC on EquipmentReadQueue.cfg. Copy the configuration under the build root and set AcceptStale to TRUE to remove the subscriber check. The negative run must violate OnlyCurrentReadCanApply. Direct reads never acquire a seed job, preview or write authority.

Unsupported is the compact-read fallback in selectEquipment. Only a current caller seeing a specific unsupported-method error may move unknown capability to legacy. Complete records compact evidence. CompactEvidenceWins rejects a late demotion after a successful sibling read. Generic validation errors use Fail. The stale and demote controls exercise both guards. Skill capacity verifies the worker's observed source digest against the inventory before the display cache accepts a report.
