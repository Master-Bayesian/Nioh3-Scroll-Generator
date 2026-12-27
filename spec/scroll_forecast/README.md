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
- Initial revelation, Finishing Touches and player edits have separate rules.
  The target-based shortest-path planner still starts from the saved record
  with its own limits, locks and threshold. No forecast row is installable.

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

## Reproduction

Use `tools/check_models.ps1 -Model ScrollForecast -Evidence <directory>`
with the project Java runtime. The positive configuration must pass and
all seven [faults](ScrollForecast.negative.json) must violate the named
invariant. Run `node --import tsx --test apps/desktop/tests/completion-forecast.test.ts`
and `node apps/workshop/verify-scroll-completion.mjs` from a configured
project checkout for the controller, the legacy path and the existing planner.

For installed PC 3.x, set `NIOH3_PC30001_EXECUTABLE` to the version-matched
game file and run the protected library test
`installed_completion_forecast_replays_choices_and_extra_attempts`. Set
`NIOH3_SCROLL_FORECAST_ARTIFACTS` to a dedicated evidence directory to keep
the projected inputs and results. Verify a nonzero control count. The case
uses the repository fixture and does not read player saves or start a game.
Extra-attempt controls compare every offer, painting, choice and resulting
byte except the count itself. They do not measure in-game replenishment.
