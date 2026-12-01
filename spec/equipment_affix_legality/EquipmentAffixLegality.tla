------------------------- MODULE EquipmentAffixLegality -------------------------
EXTENDS Naturals, FiniteSets, Sequences

CONSTANTS AllowWrongPosition, IgnoreGroup, IgnoreMasks, IgnoreCapacity,
          ChargeSpecial, ApproveUncertain, SkipPreferredCategory,
          IgnoreWeightColumn, ApproveMissingSkills, IgnoreEnvironment, RewriteReplacementMarker,
          KeepOldReplacementGroup, AllowLockedReplacement,
          KeepDrawnOfferGroup, AllowSixthOffer, SkipPreferenceDrawOnMiss,
          ApproveWithoutReplay, ChangeAffixOnRefresh, AllowDifficultyPromotionOutsideDrop,
          AllowScrollReplayWithoutGraceEvidence, ApproveUnboundOverride

VARIABLES entries, used, phase, context, verdict, drawMode, entryModes, source, environment, markers, placedMarkers, replaced, soulOffers, dropGrace, replay
vars == <<entries, used, phase, context, verdict, drawMode, entryModes, source, environment, markers, placedMarkers, replaced, soulOffers, dropGrace, replay>>

Positions == <<"special", "hell", "innate", "random", "random">>
Effects == {"set", "innate", "hell", "fire", "water", "wind", "earth", "double", "skill", "water-star", "rain", "ice"}
Categories == {"a", "b"}
Sources == {"award", "forge", "enemy", "restricted", "soul", "unknown"}
Environments == {"standard", "alternate"}
DifficultyPromotions == {"difficulty-multiplier", "source-bonus-and-difficulty"}
PositiveReplays == {"standard", "source-bonus", "scroll-grace"} \cup DifficultyPromotions
UnverifiedReplays == {"miss", "unbound-override"}

WeightColumn(slot) == IF source = "restricted" /\ Positions[slot] = "random"
                       THEN "skill"
                       ELSE "item"

InWeightColumn(e, slot) ==
    /\ (e \notin {"skill", "rain"} \/ WeightColumn(slot) = "skill")
    /\ (e # "earth" \/ WeightColumn(slot) = "item")

InEnvironment(e) ==
    /\ (e # "double" \/ environment = "alternate")
    /\ (e # "fire" \/ environment = "standard")

HasRouteEvidence == source # "unknown" /\ (source = "restricted" \/ context = "supported")
HasSkillEvidence == source # "restricted" \/ context = "supported"
Drawn(role) == role \in {"hell", "random"}

EffectRole(e) ==
    CASE e = "set" -> "special"
      [] e = "innate" -> "innate"
      [] e = "hell" -> "hell"
      [] OTHER -> "random"

Category(e) == IF e \in {"set", "innate", "hell", "fire", "wind"} THEN "a" ELSE "b"
Cap(c) == IF c = "a" THEN 1 ELSE 2

Group(e) == IF e \in {"double", "water-star"} THEN "water" ELSE e
StarRow(e) == e = "water-star"
Masks(e) == CASE e \in {"set", "wind"} -> {1}
              [] e \in {"hell", "skill"} -> {2}
              [] OTHER -> {}

RightPosition(e, slot) ==
    /\ EffectRole(e) = Positions[slot]
    /\ ~(e = "skill" /\ slot = 5)

SameGroup(left, right) == EffectRole(left) # "special" /\ Group(left) = Group(right)
SharedMask(left, right) == Masks(left) \cap Masks(right) # {}

ActualUsage(c) == Cardinality({i \in DOMAIN entries :
    /\ Positions[i] # "special"
    /\ Category(entries[i]) = c})

StaticAdmission(e) ==
    LET slot == Len(entries) + 1
        role == Positions[slot]
        category == Category(e)
    IN  /\ (AllowWrongPosition \/ RightPosition(e, slot))
        /\ (IgnoreWeightColumn \/ InWeightColumn(e, slot))
        /\ (IgnoreEnvironment \/ InEnvironment(e))
        /\ (role # "random" \/ IgnoreCapacity \/ used[category] < Cap(category))
        /\ (~Drawn(role) \/ \A i \in DOMAIN entries :
                /\ (IgnoreGroup \/ ~SameGroup(entries[i], e))
                /\ (IgnoreMasks \/ ~SharedMask(entries[i], e)))

PreferredCategory(slot) == IF slot = 4 THEN "a" ELSE "b"
CanPlace(e) ==
    /\ StaticAdmission(e)
    /\ (Positions[Len(entries)+1] # "random"
          \/ drawMode = "fallback"
          \/ SkipPreferredCategory
          \/ Category(e) = PreferredCategory(Len(entries)+1))

Init ==
    /\ entries = <<>>
    /\ entryModes = <<>>
    /\ markers = <<>>
    /\ placedMarkers = <<>>
    /\ replay = "unchecked"
    /\ replaced = "none"
    /\ soulOffers = [stage |-> "idle", remaining |-> <<>>, offered |-> <<>>, counter |-> 0,
                     refreshes |-> 0, beforeRefresh |-> "none"]
    /\ drawMode = "preferred"
    /\ used = [c \in Categories |-> 0]
    /\ phase = "placing"
    /\ context \in {"supported", "uncertain"}
    /\ source \in Sources
    /\ dropGrace = [outcome |-> IF source = "enemy" THEN "pending" ELSE "not-applicable", draws |-> 0]
    /\ environment \in Environments
    /\ (environment = "standard" \/ source \in {"award", "forge", "enemy"})
    /\ verdict = "pending"

Place(e) ==
    /\ phase = "placing"
    /\ Len(entries) < Len(Positions)
    /\ CanPlace(e)
    /\ dropGrace.outcome # "pending"
    /\ entries' = Append(entries, e)
    /\ markers' = Append(markers, StarRow(e))
    /\ placedMarkers' = Append(placedMarkers, StarRow(e))
    /\ entryModes' = Append(entryModes, drawMode)
    /\ drawMode' = "preferred"
    /\ used' = IF Positions[Len(entries)+1] # "special" \/ ChargeSpecial
                    THEN [used EXCEPT ![Category(e)] = @ + 1]
                    ELSE used
    /\ UNCHANGED <<phase, context, verdict, source, environment, replaced, soulOffers, dropGrace, replay>>

Fallback ==
    /\ phase = "placing"
    /\ Len(entries) < Len(Positions)
    /\ Positions[Len(entries)+1] = "random"
    /\ drawMode = "preferred"
    /\ \A e \in Effects : ~CanPlace(e)
    /\ drawMode' = "fallback"
    /\ UNCHANGED <<entries, used, phase, context, verdict, entryModes, source, environment, markers, placedMarkers, replaced, soulOffers, dropGrace, replay>>

Refuse(e) ==
    /\ phase = "placing"
    /\ Len(entries) < Len(Positions)
    /\ ~StaticAdmission(e)
    /\ UNCHANGED <<entries, used, context, drawMode, entryModes, source, environment, markers, placedMarkers, replaced, soulOffers, dropGrace, replay>>
    /\ phase' = "reviewed"
    /\ verdict' = IF context = "supported" THEN "unnatural" ELSE "unverified"

Finish ==
    /\ phase = "placing"
    /\ Len(entries) = Len(Positions)
    /\ phase' = "checking"
    /\ UNCHANGED <<entries, used, context, verdict, drawMode, entryModes, source,
                   environment, markers, placedMarkers, replaced, soulOffers, dropGrace, replay>>

ReplayAffixes(result) ==
    /\ phase = "checking"
    /\ result \in UnverifiedReplays \/
        (/\ (HasRouteEvidence \/ ApproveUncertain)
         /\ (HasSkillEvidence \/ ApproveMissingSkills)
         /\ (result = "standard" \/ source = "enemy" \/
             (AllowDifficultyPromotionOutsideDrop /\ result = "difficulty-multiplier"))
         /\ (result # "scroll-grace" \/ AllowScrollReplayWithoutGraceEvidence \/
             dropGrace.outcome \in {"preferred", "fallback"}))
    /\ replay' = result
    /\ phase' = "reviewed"
    /\ verdict' = IF result \in PositiveReplays \/
                       (result = "miss" /\ ApproveWithoutReplay /\ HasRouteEvidence /\ HasSkillEvidence) \/
                       (result = "unbound-override" /\ ApproveUnboundOverride)
                   THEN "natural" ELSE "unverified"
    /\ UNCHANGED <<entries, used, context, drawMode, entryModes, source,
                   environment, markers, placedMarkers, replaced, soulOffers, dropGrace>>

ResolveDropGrace ==
    /\ phase = "placing"
    /\ dropGrace.outcome = "pending"
    /\ Len(entries) = 0
    /\ \/ dropGrace' = [outcome |-> "unavailable", draws |-> 0]
       \/ dropGrace' = [outcome |-> "preferred", draws |-> 1]
       \/ dropGrace' = [outcome |-> "fallback", draws |-> IF SkipPreferenceDrawOnMiss THEN 0 ELSE 1]
    /\ UNCHANGED <<entries, used, phase, context, verdict, drawMode, entryModes,
                   source, environment, markers, placedMarkers, replaced, soulOffers, replay>>

MaxSoulOffers == 5
OtherOfferRows == <<"offer-a", "offer-a-star", "offer-b", "offer-c", "offer-d", "offer-e">>
SoulOfferRows == {"water", "water-star", "earth"} \cup {OtherOfferRows[i] : i \in DOMAIN OtherOfferRows}
SoulOfferGroup(row) == IF row = "offer-a-star" THEN "offer-a" ELSE Group(row)

ReplacementCandidate ==
    IF entries[5] = "water-star"
    THEN IF KeepOldReplacementGroup THEN "water" ELSE "earth"
    ELSE "water-star"

StartSoulOffers ==
    /\ source = "soul"
    /\ phase = "reviewed"
    /\ Len(entries) = Len(Positions)
    /\ entries[5] \in {"water-star", "earth"}
    /\ soulOffers.stage = "idle"
    /\ LET candidate == <<ReplacementCandidate>>
       IN \E pool \in {candidate \o OtherOfferRows, candidate, <<>>} :
            soulOffers' = [soulOffers EXCEPT !.stage = "drawing", !.remaining = pool]
    /\ UNCHANGED <<entries, used, phase, context, verdict, drawMode,
                   entryModes, source, environment, markers, placedMarkers, replaced, dropGrace, replay>>

AppendSoulOffer(position) ==
    /\ soulOffers.stage = "drawing"
    /\ position \in DOMAIN soulOffers.remaining
    /\ Len(soulOffers.offered) < MaxSoulOffers + (IF AllowSixthOffer THEN 1 ELSE 0)
    /\ LET selected == soulOffers.remaining[position]
           rest == SubSeq(soulOffers.remaining, 1, position - 1)
                   \o SubSeq(soulOffers.remaining, position + 1, Len(soulOffers.remaining))
       IN soulOffers' = [soulOffers EXCEPT
           !.offered = Append(@, selected),
           !.remaining = IF KeepDrawnOfferGroup THEN rest
                         ELSE SelectSeq(rest, LAMBDA row : SoulOfferGroup(row) # SoulOfferGroup(selected))]
    /\ UNCHANGED <<entries, used, phase, context, verdict, drawMode,
                   entryModes, source, environment, markers, placedMarkers, replaced, dropGrace, replay>>

DrawSoulOffer == \E i \in DOMAIN soulOffers.remaining : AppendSoulOffer(i)

FinishSoulOffers ==
    /\ soulOffers.stage = "drawing"
    /\ (Len(soulOffers.offered) >= MaxSoulOffers \/ soulOffers.remaining = <<>>)
    /\ soulOffers' = [soulOffers EXCEPT !.stage = "ready"]
    /\ UNCHANGED <<entries, used, phase, context, verdict, drawMode,
                   entryModes, source, environment, markers, placedMarkers, replaced, dropGrace, replay>>

RefreshSoulOffers ==
    /\ source = "soul"
    /\ soulOffers.stage = "ready"
    /\ soulOffers.refreshes = 0
    /\ entries' = IF ChangeAffixOnRefresh /\
                        (\A i \in 1..4 : ~SameGroup(entries[i], ReplacementCandidate)
                            /\ ~SharedMask(entries[i], ReplacementCandidate))
                   THEN [entries EXCEPT ![5] = ReplacementCandidate]
                   ELSE entries
    /\ soulOffers' = [soulOffers EXCEPT
        !.stage = "idle",
        !.remaining = <<>>,
        !.offered = <<>>,
        !.counter = @ + 1,
        !.refreshes = @ + 1,
        !.beforeRefresh = entries[5]]
    /\ UNCHANGED <<used, phase, context, verdict, drawMode, entryModes, source,
                   environment, markers, placedMarkers, replaced, dropGrace, replay>>

ReplacementGroupUnlocked(e) == Group(e) = "earth" \/ context = "supported"

ReplaceSoulAffix ==
    /\ source = "soul"
    /\ phase = "reviewed"
    /\ Len(entries) = Len(Positions)
    /\ entries[5] \in {"water-star", "earth"}
    /\ soulOffers.stage = "ready"
    /\ soulOffers' = [soulOffers EXCEPT !.stage = "applied", !.counter = @ + 1]
    /\ LET replacement == ReplacementCandidate
       IN /\ (\E i \in DOMAIN soulOffers.offered : soulOffers.offered[i] = replacement)
          /\ (KeepOldReplacementGroup \/ Group(entries[5]) # Group(replacement))
          /\ (AllowLockedReplacement \/ ReplacementGroupUnlocked(replacement))
          /\ \A i \in 1..4 : ~SameGroup(entries[i], replacement)
                              /\ ~SharedMask(entries[i], replacement)
          /\ entries' = [entries EXCEPT ![5] = replacement]
          /\ markers' = IF RewriteReplacementMarker
                        THEN [markers EXCEPT ![5] = StarRow(replacement)]
                        ELSE markers
    /\ replaced' = entries[5]
    /\ UNCHANGED <<used, phase, context, verdict, drawMode, entryModes,
                   source, environment, placedMarkers, dropGrace, replay>>

Done == phase = "reviewed" /\ UNCHANGED vars

FinitePlace == \E e \in Effects : Place(e)
FiniteRefuse == \E e \in Effects : Refuse(e)
FiniteReplay == \E result \in (PositiveReplays \cup UnverifiedReplays) : ReplayAffixes(result)
Next == ResolveDropGrace \/ FinitePlace \/ Fallback \/ FiniteRefuse \/ Finish \/ FiniteReplay
        \/ StartSoulOffers \/ DrawSoulOffer \/ FinishSoulOffers \/ RefreshSoulOffers \/ ReplaceSoulAffix \/ Done
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ entries \in Seq(Effects)
    /\ Len(entries) <= Len(Positions)
    /\ used \in [Categories -> 0..Len(Positions)]
    /\ phase \in {"placing", "checking", "reviewed"}
    /\ context \in {"supported", "uncertain"}
    /\ source \in Sources
    /\ environment \in Environments
    /\ verdict \in {"pending", "unnatural", "unverified", "natural"}
    /\ drawMode \in {"preferred", "fallback"}
    /\ entryModes \in Seq({"preferred", "fallback"})
    /\ Len(entryModes) = Len(entries)
    /\ markers \in Seq(BOOLEAN)
    /\ placedMarkers \in Seq(BOOLEAN)
    /\ Len(markers) = Len(entries)
    /\ Len(placedMarkers) = Len(entries)
    /\ replaced \in Effects \cup {"none"}
    /\ dropGrace.outcome \in {"pending", "not-applicable", "unavailable", "preferred", "fallback"}
    /\ dropGrace.draws \in 0..1
    /\ replay \in (PositiveReplays \cup UnverifiedReplays \cup {"unchecked"})
    /\ soulOffers.counter \in 0..2
    /\ soulOffers.refreshes \in 0..1
    /\ soulOffers.beforeRefresh \in Effects \cup {"none"}
    /\ soulOffers.stage \in {"idle", "drawing", "ready", "applied"}
    /\ soulOffers.remaining \in Seq(SoulOfferRows)
    /\ soulOffers.offered \in Seq(SoulOfferRows)

SlotPlacementIsEligible == \A i \in DOMAIN entries : RightPosition(entries[i], i)

DrawnGroupsDoNotRepeat ==
    \A i, j \in DOMAIN entries :
        i < j /\ Drawn(Positions[j]) => ~SameGroup(entries[i], entries[j])

DrawnMasksDoNotOverlap ==
    \A i, j \in DOMAIN entries :
        i < j /\ Drawn(Positions[j]) => ~SharedMask(entries[i], entries[j])

RandomDrawsRespectCapacity ==
    \A j \in DOMAIN entries : Positions[j] = "random" =>
        Cardinality({i \in 1..j :
              Positions[i] # "special" /\ Category(entries[i]) = Category(entries[j])})
            <= Cap(Category(entries[j]))

PreferredDrawRespectsSlotCategory ==
    \A i \in DOMAIN entries : Positions[i] = "random" /\ entryModes[i] = "preferred" =>
        Category(entries[i]) = PreferredCategory(i)

SpecialNeverConsumesCapacity == \A c \in Categories : used[c] = ActualUsage(c)
UncertainRecordIsNeverNatural == verdict = "natural" => HasRouteEvidence
MissingSkillStateIsNeverNatural == verdict = "natural" => HasSkillEvidence
WeightColumnMatchesSlot == \A i \in DOMAIN entries : InWeightColumn(entries[i], i)
EnvironmentMatchesCandidate == \A i \in DOMAIN entries : InEnvironment(entries[i])
ReplacementPreservesSlotMarker == markers = placedMarkers
ReplacementChangesGroup == replaced # "none" => Group(entries[5]) # Group(replaced)
ReplacementGroupIsUnlocked == replaced # "none" => ReplacementGroupUnlocked(entries[5])

GracePreferenceConsumesOneDraw ==
    dropGrace.draws = IF dropGrace.outcome \in {"preferred", "fallback"} THEN 1 ELSE 0

SoulOfferGroupsAreUnique ==
    \A i, j \in DOMAIN soulOffers.offered :
        i < j => SoulOfferGroup(soulOffers.offered[i]) # SoulOfferGroup(soulOffers.offered[j])

SoulOffersRespectLimit == Len(soulOffers.offered) <= MaxSoulOffers
ScrollPreferenceRequiresEligibleDraw ==
    replay = "scroll-grace" =>
        /\ source = "enemy"
        /\ dropGrace.outcome \in {"preferred", "fallback"}
        /\ dropGrace.draws = 1
UnboundOverrideIsPending == replay = "unbound-override" => verdict = "unverified"
NaturalRequiresReplay == verdict = "natural" => replay \in PositiveReplays
SourceBonusRequiresDrop == replay \in {"source-bonus", "source-bonus-and-difficulty"} => source = "enemy"
DifficultyPromotionRequiresDrop == replay \in DifficultyPromotions => source = "enemy"
SoulCounterTracksActions ==
    soulOffers.counter = soulOffers.refreshes + (IF soulOffers.stage = "applied" THEN 1 ELSE 0)
RefreshKeepsAffix ==
    soulOffers.refreshes > 0 /\ soulOffers.stage # "applied" => entries[5] = soulOffers.beforeRefresh
=============================================================================
