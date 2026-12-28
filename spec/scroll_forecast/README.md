# Scroll forecast

Scroll Editor shows ordinary completions along one path. It uses the same
worker as the single-step request. The default choice at each new round is
to keep existing effects. The selected action determines the painting and
the **entire** next record. Prefixes, counters, slot order and residual bytes
matter even when all visible effect names match.

## Use and bounds

- Start with at most five rounds. Extend once to a horizon of ten. The
  available challenge count can end the first path earlier. The view
  labels rounds that explicitly assume a replenished attempt.
- Select a row to inspect its offers and painting. Compare expands only
  that round's immediate successors, including the decline branch. The
  visual comparison uses position, effect ID, raw value and percentile.
  It issues at most eight step requests. A subsequent choice replaces the
  suffix of the path. No descendant is explored for an unselected alternative.
- A cache holds up to 48 predictions by the full 232-byte input in one
  snapshot and context. Six undo entries hold bounded path references.
  Visits, undo and opening or closing the larger view do not issue requests.
  The history and comparisons are private to this editor mount.
- Real attempts use the returned record verbatim. At zero, only a player
  action explicitly labeled for simulation can supply a hypothetical attempt.
  It sets byte `+0x33` to one in the read-only request copy. The original
  record, editor, saves and running game are untouched. An extra attempt
  assumes no other change. All predictions in this view use preservation
  threshold zero. Each step must advance the counter once and use one attempt.
- On PC 3.x, start from a revealed record. A successful Finishing Touches
  transition consumes the unfinished slot before a later round can paint.
  Both the guided path and planner read the resulting Grace after the slot
  exchange. The PC 2.x fixture keeps its ordinary completion rules.
- Reading an unchanged save locks the controls temporarily. A change to
  save identity, digest, slot, record or draft invalidates the old path.
  The standalone planner can also start with the worker's read-only
  first-clear projection. No forecast row is installable.

## Transitions and evidence

The [model](ScrollForecast.tla) uses three visible rounds, one available
attempt and two alternatives. One completed read stands for one transition.
A comparison inspects direct children only. Choice changes and undo are
represented by a change to the effective branch. The implementation restores
the full prior path on undo. The abstraction omits display focus and LRU order.

| Transition and invariant | Implementation | Injected failure |
| --- | --- | --- |
| Read, Finish, SingleRead, DepthBound | CompletionForecast.run, read and useCompletionForecast pending owner | overlap |
| Compare, NextChild, ImmediateAlternatives | compare and the bounded returned branches | expand-descendants |
| Switch, LateReply, VisibleOwner | Engine lifetime, context check, stop and cancellation after awaited requests | late-reply |
| Choose, ExactBranch | choose retains only a valid prefix, then branchOf selects the worker's exact bytes | keep-wrong-path |
| AllowExtra, ExplicitExtra | start or extend with explicit assumption, nextInput with zero attempts | assume-extra |
| ReadOnly | Only scroll_completion_predict is available to the controller | publish-write |
| FailOrStop, PrefixKept | Completed rows survive cancellation or a worker failure | erase-on-error |
| WorkerBusy, PrefixKept | Editor passes temporary work separately from draftChanged. ScrollCompletion retains its scope and route key | erase-on-busy |

## Target planning

[ForecastPlanning](ForecastPlanning.tla) abstracts a request into a record
owner, one terminal result and a bounded frontier. The two identities model
one replacement while a read drains. The three-state budget represents the
real admission check before insertion. A scroll request here always asks
to lock painting. A Soul Core request represents one proposed replacement,
with grade 3 standing for grades 3 through 5. The model does not prove RNG
or extraction. The installed-resource and browser cases exercise those
separately.

| Transition and invariant | Implementation | Injected failure |
| --- | --- | --- |
| Begin, SeedIsPreview | Candidate preview returns forecast_record separately from the insert candidate. It never mints a reference in simulation | seed-replaces-insert |
| SwitchOrCancel, Release, CurrentRequest | Forecast tab visibility, current intent or abort controller, serialized save observer and digest check | stale-publish |
| Enqueue, FrontierBound | Soul Core search checks admission before adding any successor, including refresh and success | check-after-enqueue |
| Complete, PaintedWhenLocked | A scroll goal must also reach its locked painting. Later exchanges track the resulting physical slot | goal-before-paint |
| Enqueue, InnatesKept | ShrineMenu excludes both innate positions before considering marker flags | lost-marker |
| Complete, GradeLimit | ShrineMenu, possible and search use the rarity cap. The UI shares maxStarMarkers with the editor | grade-blind |

The Shrine permits at most 0, 0, 1, 2, 2 and 2 stars at grades 0 through
5 respectively. Existing stars must match the effect row. Replacements
use current unlocks. The [PC 3.x Soul Core study](../../docs/knowledge/versions/pc-v3.00.02/soul-core-two-star-re.md)
describes the grade and slot evidence. Search is limited to 20 actions,
180,000 states and a five-second time budget sampled during expansion.
Each target identifies one disjoint set of IDs including its primary.
Scroll inputs allow up to seven sets of 16 and Soul Cores two sets of
256. A malformed set returns AFFIX_QUERY_INVALID. A changed save returns
SAVE_VIEW_STALE. No search result authorizes a write.

## Reproduction

Use `tools/check_models.ps1 -Model ScrollForecast,ForecastPlanning -Evidence <directory>`
with the project Java runtime. The positive configuration must pass and
all [path](ScrollForecast.negative.json) and [planning](ForecastPlanning.negative.json)
faults must violate their named invariants. Run `node --import tsx --test apps/desktop/tests/completion-forecast.test.ts`
and both `node apps/workshop/verify-scroll-completion.mjs` and
`node apps/workshop/verify-forecast-picker.mjs` from a configured
project checkout for the controller, the legacy path and the existing planner.

For installed PC 3.x, set `NIOH3_PC30001_EXECUTABLE` to the version-matched
game file and run the protected library test
`installed_completion_forecast_replays_choices_and_extra_attempts`. Set
`NIOH3_SCROLL_FORECAST_ARTIFACTS` to a dedicated evidence directory to keep
the projected inputs and results. Verify a nonzero control count. The case
uses the repository fixture and does not read player saves or start a game.
Extra-attempt controls compare every offer, painting, choice and resulting
byte except the count itself. They do not measure in-game replenishment.
