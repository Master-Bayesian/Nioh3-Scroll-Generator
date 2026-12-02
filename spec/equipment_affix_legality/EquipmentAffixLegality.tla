------------------------- MODULE EquipmentAffixLegality -------------------------
EXTENDS Naturals, FiniteSets, Sequences

CONSTANTS AllowWrongPosition, IgnoreGroup, IgnoreMasks, IgnoreCapacity,
          ChargeSpecial, ApproveUncertain, SkipPreferredCategory,
          IgnoreWeightColumn, CollapseSkillSlots, ApproveMissingSkills, IgnoreEnvironment, RewriteReplacementMarker,
          KeepOldReplacementGroup, AllowLockedReplacement,
          KeepDrawnOfferGroup, AllowSixthOffer, SkipPreferenceDrawOnMiss,
          ApproveWithoutReplay, IgnoreStaticValue, ChangeAffixOnRefresh, AllowDifficultyPromotionOutsideDrop,
          AllowScrollReplayWithoutGraceEvidence, ApproveUnboundOverride,
          IgnoreCrucibleRegion, IgnoreRewardEligibility, IgnoreReplayFieldMismatch,
          IgnoreRewardActor, IgnoreRewardLevel, AssumeRewardLicense, IgnoreRewardKind,
          AssumePostPredecessor, AcceptUnavailablePostOffer, IgnorePostCounter, IgnorePostSlotLock,
          StoneIgnorePicker, StoneIgnoreStage, StoneIgnoreCapacity, StoneForgetNewGroups, StoneRewriteOld, StoneSkipMaturity, ApproveUnboundHeader, AcceptUnacquiredScroll, StoneWritePastEnd, ApproveConstructorOnly,
          IgnoreOrdinaryRankOrChance, IgnoreChallengeDonor, RestartSecondReward,
          DecoupleOrdinaryRarityTrial, IgnoreForgeAdmission, IgnoreForgeHeader,
          SkipCampaignAccess, IgnoreSavedRankClock, SkipCoreSlotPrefix, UseProvisionalCoreGrade, IgnoreCoreWallet,
          SkipSiblingSlots, KeepConvertedPrecursor, AssumeNormalPlacement, SkipTemperGuard, SkipTemperDebit, ReuseWorkshopFunds

VARIABLES entries, used, phase, context, verdict, drawMode, entryModes, source, environment, markers, placedMarkers, replaced, soulOffers, dropGrace, replay, replayInputs, stone, origin
baseVars == <<entries, used, phase, context, verdict, drawMode, entryModes, source, environment, markers, placedMarkers, replaced, soulOffers, dropGrace, replay, replayInputs>>
vars == <<baseVars,stone,origin>>

Positions == <<"special", "hell", "innate", "random", "random">>
Effects == {"set", "innate", "hell", "fire", "water", "wind", "earth", "double", "skill", "water-star", "rain", "ice"}
Categories == {"a", "b"}
Sources == {"award", "forge", "enemy", "restricted", "soul", "unknown"}
Environments == {"standard", "alternate"}
DifficultyPromotions == {"difficulty-multiplier", "source-bonus-and-difficulty"}
RewardReplays == {"equipment-reward", "scroll-equipment-reward"}
GraceReplays == {"scroll-grace", "crucible-scroll", "scroll-equipment-reward"}
PostReplays == {"smith-regular", "smith-grace", "soul-commit"}
PositiveReplays == {"standard", "source-bonus", "forge-issue"} \cup GraceReplays \cup RewardReplays \cup DifficultyPromotions \cup PostReplays
UnverifiedReplays == {"miss", "unbound-override", "field-mismatch", "header-mismatch", "constructor-only"}

NoInputs == [terrain |-> 0, activeRegion |-> 0, kind |-> "ordinary", threshold |-> 0,
             inPool |-> FALSE, unlocked |-> FALSE, qualifiedActor |-> FALSE, acquiredScroll |-> FALSE,
             levelOK |-> FALSE, edition |-> "base", licensed |-> FALSE, actorKind |-> 4,
             recipe |-> FALSE, funds |-> FALSE, materials |-> FALSE, header |-> FALSE,
             predecessor |-> FALSE, offered |-> FALSE, slotOpen |-> FALSE, counter |-> 0, nextCounter |-> 0,
             observedRoll |-> 0, observedValue |-> 18]
RewardInputs == [NoInputs EXCEPT !.kind = "guaranteed", !.threshold = 10000,
                                  !.inPool = TRUE, !.unlocked = TRUE, !.qualifiedActor = TRUE, !.acquiredScroll = TRUE,
                                  !.levelOK = TRUE, !.actorKind = 3]
ForgeInputs == [NoInputs EXCEPT !.recipe=TRUE, !.funds=TRUE, !.materials=TRUE, !.header=TRUE]
ForgeAdmission(p) == p.recipe /\ p.funds /\ p.materials
PostInputs(result) == [NoInputs EXCEPT !.predecessor = TRUE, !.offered = TRUE, !.slotOpen = TRUE,
                         !.counter = 1, !.nextCounter = IF result = "soul-commit" THEN 0 ELSE 1]
PostGuard(result,p,ignoreBefore,ignoreOffer,ignoreCounter,ignoreLock) ==
    /\ (p.predecessor \/ ignoreBefore) /\ (p.offered \/ ignoreOffer) /\ (p.slotOpen \/ ignoreLock)
    /\ (ignoreCounter \/ p.nextCounter = (IF result = "soul-commit" THEN (p.counter+1)%2 ELSE p.counter))
InputsFor(result) ==
    CASE result = "crucible-scroll" ->
           {[NoInputs EXCEPT !.terrain = t, !.activeRegion = a] : t \in {0, 200}, a \in {0, 200, 401}}
      [] result \in RewardReplays ->
           {RewardInputs, [RewardInputs EXCEPT !.acquiredScroll = FALSE], [RewardInputs EXCEPT !.kind = "weighted", !.threshold = 2000],
            [RewardInputs EXCEPT !.edition = "dlc8", !.licensed = TRUE],
            [RewardInputs EXCEPT !.edition = "dlc8"], [RewardInputs EXCEPT !.qualifiedActor = FALSE],
            [RewardInputs EXCEPT !.levelOK = FALSE], [RewardInputs EXCEPT !.actorKind = 4],
            [RewardInputs EXCEPT !.actorKind = 2],
            [RewardInputs EXCEPT !.kind = "weighted", !.threshold = 2000, !.actorKind = 2],
            [RewardInputs EXCEPT !.inPool = FALSE], [RewardInputs EXCEPT !.unlocked = FALSE],
            [RewardInputs EXCEPT !.kind = "ordinary"], [RewardInputs EXCEPT !.threshold = 8921]}
      [] result = "forge-issue" ->
           {ForgeInputs,[ForgeInputs EXCEPT !.recipe=FALSE],[ForgeInputs EXCEPT !.funds=FALSE],
            [ForgeInputs EXCEPT !.materials=FALSE],[ForgeInputs EXCEPT !.header=FALSE]}
      [] result \in PostReplays ->
           LET p == PostInputs(result) IN
               {p,[p EXCEPT !.predecessor = FALSE],[p EXCEPT !.offered = FALSE],
                [p EXCEPT !.slotOpen = FALSE],[p EXCEPT !.nextCounter = 1-@]}
      [] OTHER -> {NoInputs}
JointRegion(p) == p.terrain > 0 /\ p.terrain = p.activeRegion
KindSuppliesAttempt(p) ==
    IF p.kind = "guaranteed" THEN p.actorKind \in {2,3} ELSE p.actorKind # 2

RewardGuard(p, ignoreActor, ignoreLevel, assumeLicense, ignoreKind) ==
    /\ p.inPool /\ p.unlocked
    /\ (p.qualifiedActor \/ ignoreActor) /\ (p.levelOK \/ ignoreLevel)
    /\ (p.edition = "base" \/ p.licensed \/ assumeLicense)
    /\ (KindSuppliesAttempt(p) \/ ignoreKind)
    /\ <<p.kind, p.threshold>> \in {<<"guaranteed", 10000>>, <<"weighted", 2000>>}

EligibleReward(p) == p.acquiredScroll /\ RewardGuard(p, FALSE, FALSE, FALSE, FALSE)

NativeWeightColumn(slot) == IF source = "restricted" /\ slot = 4 THEN "skill" ELSE "item"
WeightColumn(slot) ==
    IF CollapseSkillSlots /\ source = "restricted" /\ Positions[slot] = "random"
    THEN "skill"
    ELSE NativeWeightColumn(slot)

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

StoneIdle == [stage |-> "idle", kind |-> "accessory", sourceOK |-> FALSE,
              gradeOK |-> FALSE, mature |-> FALSE, old |-> <<>>, kept |-> <<>>, added |-> <<>>]
StoneCat(e) == CASE e \in {"duration","water-damage"} -> "single"
                  [] e = "old-mask" -> "old" [] e = "new-mask" -> "new"
                  [] OTHER -> "grace"
StoneCap(c) == 1
StoneLimit == 4
StoneUse(seq,c) == Cardinality({i \in DOMAIN seq : StoneCat(seq[i]) = c})
StoneDeposit ==
    /\ stone.stage = "idle" /\ source = "award" /\ context = "supported" /\ environment = "standard"
    /\ phase = "placing" /\ entries = <<>>
    /\ \E kind \in {"armor","accessory"}, reachable, grade \in BOOLEAN,
          old \in {<<"duration">>,<<"old-mask">>} :
         /\ (kind = "accessory" \/ StoneIgnorePicker) /\ reachable
         /\ (grade \/ StoneIgnoreStage)
         /\ stone' = [stone EXCEPT !.stage = "deposited", !.kind = kind, !.sourceOK = reachable,
                        !.gradeOK = grade, !.old = old, !.kept = old]
    /\ UNCHANGED baseVars
StoneAppend ==
    /\ stone.stage \in {"deposited", "appending"} /\ Len(stone.added) < 2
    /\ (Len(stone.kept \o stone.added) < StoneLimit \/ StoneWritePastEnd)
    /\ \E e \in {"water-damage", "new-mask", "grace"} :
         /\ (e = "grace" \/ StoneIgnoreCapacity \/ StoneUse(stone.kept \o stone.added, StoneCat(e)) < StoneCap(StoneCat(e)))
         /\ (StoneForgetNewGroups \/ \A i \in DOMAIN stone.added : stone.added[i] # e)
         /\ stone' = [stone EXCEPT !.stage = "appending", !.added = Append(@,e),
                         !.kept = IF StoneRewriteOld THEN <<>> ELSE @]
    /\ UNCHANGED baseVars
StoneMature ==
    /\ stone.stage = "appending" \/ (stone.stage = "deposited" /\ Len(stone.kept) = StoneLimit)
    /\ stone' = [stone EXCEPT !.stage = "mature", !.mature = TRUE]
    /\ UNCHANGED baseVars
StoneReturn ==
    /\ stone.stage = "mature" \/ (StoneSkipMaturity /\ stone.stage = "appending")
    /\ stone' = [stone EXCEPT !.stage = "returned"]
    /\ verdict' = "natural" /\ phase' = "reviewed" /\ replay' = "stone-return"
    /\ UNCHANGED <<entries,used,context,drawMode,entryModes,source,environment,markers,
                   placedMarkers,replaced,soulOffers,dropGrace,replayInputs>>
StoneRedeposit ==
    /\ stone.stage = "returned"
    /\ stone' = [stone EXCEPT !.stage = "deposited", !.mature = FALSE,
                  !.old = stone.kept \o stone.added, !.kept = stone.kept \o stone.added, !.added = <<>>]
    /\ verdict' = "pending" /\ phase' = "placing" /\ replay' = "unchecked"
    /\ UNCHANGED <<entries,used,context,drawMode,entryModes,source,environment,markers,
                   placedMarkers,replaced,soulOffers,dropGrace,replayInputs>>
StoneCancel ==
    /\ stone.stage \in {"deposited","appending","mature"}
    /\ stone' = [stone EXCEPT !.stage = "cancelled", !.added = <<>>, !.kept = stone.old]
    /\ UNCHANGED baseVars
StoneAdmissionBound == stone.stage # "idle" => stone.kind = "accessory" /\ stone.sourceOK /\ stone.gradeOK
StoneRetainsPrecursor == stone.kept = stone.old
StoneNeverOverwritesFullRecord == Len(stone.kept \o stone.added) <= StoneLimit
StoneChargesOldCategories == \A c \in {"single","old","new"} : StoneUse(stone.kept \o stone.added,c) <= StoneCap(c)
StoneNewGroupsUnique == \A i,j \in DOMAIN stone.added : i < j => stone.added[i] # stone.added[j]
StoneReturnIsMature == replay = "stone-return" => stone.stage = "returned" /\ stone.mature

OriginIdle == [stage |-> "idle", rankOK |-> FALSE, chanceOK |-> FALSE,
               donorOK |-> FALSE, divine |-> FALSE, rolledPlus |-> FALSE, clock |-> 0, beforeSecond |-> 0,
               path |-> "none", accessible |-> FALSE, precedingSlots |-> FALSE, groupGrade |-> 0,
               provisional |-> 0, finalGrade |-> 0, corrected |-> FALSE, secondCorrection |-> FALSE,
               lane |-> "first", prefix |-> FALSE, selected |-> FALSE, converted |-> FALSE, normal |-> FALSE,
               held |-> 0, wallet |-> 0, prior |-> 0, guard |-> 0, debit |-> 0]
PickOrdinaryScroll ==
    /\ origin.stage = "idle" /\ phase = "checking" /\ source = "enemy"
    /\ context = "supported" /\ environment = "standard"
    /\ \E rank, chance, visited, settled, grant, world, cap \in BOOLEAN :
        LET access == visited /\ settled /\ grant /\ world /\ cap
        IN /\ ((rank /\ chance) \/ IgnoreOrdinaryRankOrChance)
           /\ (access \/ SkipCampaignAccess)
           /\ origin' = [OriginIdle EXCEPT !.stage = "issued", !.path = "scroll", !.accessible = access,
                         !.rankOK = rank, !.chanceOK = chance]
    /\ UNCHANGED baseVars
MergeToChallenge ==
    /\ origin.stage = "issued"
    /\ \E owned, sameTier, baseCleared \in BOOLEAN :
        LET valid == owned /\ sameTier /\ baseCleared
        IN /\ (valid \/ IgnoreChallengeDonor)
           /\ origin' = [origin EXCEPT !.stage = "playable", !.donorOK = valid]
    /\ UNCHANGED baseVars
AdmitMissionEnemy ==
    /\ origin.stage = "playable"
    /\ origin' = [origin EXCEPT !.stage = "enemy"]
    /\ UNCHANGED baseVars
IssueOrdinaryDrop ==
    /\ origin.stage = "second-issued"
    /\ \E divine, plusCheck, rankEnabled, boosted \in BOOLEAN :
        LET correction == rankEnabled /\ ~boosted
            draws == (IF divine /\ ~DecoupleOrdinaryRarityTrial THEN 11 ELSE 10)
                     + (IF plusCheck THEN 1 ELSE 0) + (IF correction /\ ~IgnoreSavedRankClock THEN 2 ELSE 0)
        IN origin' = [origin EXCEPT !.stage = "ordinary-issued", !.lane = "ordinary", !.divine = divine,
                       !.rolledPlus = plusCheck, !.clock = draws, !.corrected = correction]
    /\ UNCHANGED baseVars
IssueFirstReward ==
    /\ origin.stage = "enemy"
    /\ \E correction \in BOOLEAN :
        origin' = [origin EXCEPT !.stage = "first-issued", !.corrected = correction,
                    !.clock = 9 + (IF correction /\ ~IgnoreSavedRankClock THEN 2 ELSE 0)]
    /\ UNCHANGED baseVars
IssueSecondReward ==
    /\ origin.stage = "first-issued"
    /\ \E correction \in BOOLEAN, lane \in {"first","second"} :
       LET start == IF RestartSecondReward THEN 0 ELSE origin.clock
       IN origin' = [origin EXCEPT !.stage = "second-issued", !.lane = lane, !.beforeSecond = start, !.secondCorrection = correction,
                      !.clock = start + 9 + (IF correction /\ ~IgnoreSavedRankClock THEN 2 ELSE 0)]
    /\ UNCHANGED baseVars

StartCampaignCore ==
    /\ origin.stage = "idle" /\ source = "soul" /\ phase = "checking"
    /\ context = "supported" /\ environment = "standard"
    /\ \E settled, grant, world, preceding, admitted, normal \in BOOLEAN :
       /\ settled /\ grant /\ world /\ admitted /\ (normal \/ AssumeNormalPlacement)
       /\ (preceding \/ SkipCoreSlotPrefix)
       /\ origin' = [OriginIdle EXCEPT !.path = "core", !.stage = "core-slot",
                      !.accessible = TRUE, !.normal = normal, !.precedingSlots = preceding]
    /\ UNCHANGED baseVars
IssueCampaignCore ==
    /\ origin.stage = "core-slot"
    /\ \E provisional, fromGroup \in 1..2 :
        origin' = [origin EXCEPT !.stage = "core-issued", !.provisional = provisional, !.groupGrade = fromGroup,
                   !.finalGrade = IF UseProvisionalCoreGrade THEN provisional ELSE fromGroup]
    /\ UNCHANGED baseVars
Init ==
    /\ origin = OriginIdle
    /\ stone = StoneIdle
    /\ entries = <<>>
    /\ entryModes = <<>>
    /\ markers = <<>>
    /\ placedMarkers = <<>>
    /\ replay = "unchecked"
    /\ replayInputs = NoInputs
    /\ replaced = "none"
    /\ source \in Sources
    /\ \E budget \in (IF source = "soul" THEN {1,3} ELSE {0}) :
        soulOffers = [stage |-> "idle", remaining |-> <<>>, offered |-> <<>>, counter |-> 0,
                      refreshes |-> 0, beforeRefresh |-> "none", budget |-> budget, spent |-> 0]
    /\ drawMode = "preferred"
    /\ used = [c \in Categories |-> 0]
    /\ phase = "placing"
    /\ context \in {"supported", "uncertain"}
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

StaticValueMatches(p) ==
    p.observedValue = (IF p.observedRoll = 0 THEN 18 ELSE 20)

ReviewStaticAffixes(roll, raw) ==
    /\ phase = "checking"
    /\ LET observed == [NoInputs EXCEPT !.observedRoll = roll, !.observedValue = raw] IN
        /\ replayInputs' = observed
        /\ verdict' = IF context # "supported" \/ ~HasSkillEvidence THEN "unverified"
                        ELSE IF StaticValueMatches(observed) \/ IgnoreStaticValue THEN "natural"
                        ELSE "unnatural"
    /\ replay' = "constraints"
    /\ phase' = "reviewed"
    /\ UNCHANGED <<entries, used, context, drawMode, entryModes, source,
                   environment, markers, placedMarkers, replaced, soulOffers, dropGrace>>

ReplayAffixes(result, inputs) ==
    /\ phase = "checking"
    /\ result \in UnverifiedReplays \/
        (/\ (HasRouteEvidence \/ ApproveUncertain)
         /\ (HasSkillEvidence \/ ApproveMissingSkills)
         /\ (result = "standard" \/ (result = "forge-issue" /\ source = "forge") \/ (source = "enemy" /\ result \notin PostReplays) \/
             (result \in {"smith-regular","smith-grace"} /\ source = "forge") \/
             (result = "soul-commit" /\ source = "soul") \/
             (AllowDifficultyPromotionOutsideDrop /\ result = "difficulty-multiplier"))
         /\ (result \notin GraceReplays \/ AllowScrollReplayWithoutGraceEvidence \/
             dropGrace.outcome \in {"preferred", "fallback"})
         /\ (result \notin PostReplays \/ PostGuard(result,inputs,AssumePostPredecessor,
                    AcceptUnavailablePostOffer,IgnorePostCounter,IgnorePostSlotLock))
         /\ (result # "forge-issue" \/ (source="forge" /\ (ForgeAdmission(inputs) \/ IgnoreForgeAdmission)
                                                   /\ (inputs.header \/ IgnoreForgeHeader)))
         /\ (result # "crucible-scroll" \/ IgnoreCrucibleRegion \/ JointRegion(inputs))
         /\ (result \notin RewardReplays \/ IgnoreRewardEligibility \/
             ((inputs.acquiredScroll \/ AcceptUnacquiredScroll) /\ RewardGuard(inputs, IgnoreRewardActor, IgnoreRewardLevel, AssumeRewardLicense, IgnoreRewardKind))))
    /\ replayInputs' = inputs
    /\ replay' = result
    /\ phase' = "reviewed"
    /\ verdict' = IF result \in PositiveReplays \/
                       (result = "miss" /\ ApproveWithoutReplay /\ HasRouteEvidence /\ HasSkillEvidence) \/
                       (result = "unbound-override" /\ ApproveUnboundOverride) \/
                       (result = "header-mismatch" /\ ApproveUnboundHeader) \/
                       (result = "constructor-only" /\ ApproveConstructorOnly) \/
                       (result = "field-mismatch" /\ IgnoreReplayFieldMismatch /\ HasRouteEvidence /\ HasSkillEvidence)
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
    /\ (soulOffers.spent + 1 <= soulOffers.budget \/ IgnoreCoreWallet)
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
        !.refreshes = @ + 1, !.spent = @ + 1,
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
    /\ (soulOffers.spent + 2 <= soulOffers.budget \/ IgnoreCoreWallet)
    /\ soulOffers' = [soulOffers EXCEPT !.stage = "applied", !.counter = @ + 1, !.spent = @ + 2]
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
FiniteReplay == \E result \in (PositiveReplays \cup UnverifiedReplays) :
                    \E inputs \in InputsFor(result) : ReplayAffixes(result, inputs)
FiniteStaticReview == \E roll \in 0..1, raw \in {18,19,20} : ReviewStaticAffixes(roll,raw)
CoreNext == FiniteStaticReview \/ FiniteReplay \/ (/\ UNCHANGED replayInputs
                         /\ (ResolveDropGrace \/ FinitePlace \/ Fallback \/ FiniteRefuse \/ Finish
                             \/ StartSoulOffers \/ DrawSoulOffer \/ FinishSoulOffers
                             \/ RefreshSoulOffers \/ ReplaceSoulAffix \/ Done))
ReviewCampaignCore ==
    /\ origin.stage = "core-issued"
    /\ ReplayAffixes("standard",NoInputs)
    /\ origin' = [origin EXCEPT !.stage = "reviewed"]

PublicSettlement ==
    /\ origin.stage \in {"ordinary-issued","second-issued"}
    /\ \E prefix, selected, converted \in BOOLEAN :
       /\ (prefix \/ SkipSiblingSlots)
       /\ (selected = converted \/ KeepConvertedPrecursor)
       /\ origin' = [origin EXCEPT !.stage="settled", !.prefix=prefix,
                         !.selected=selected, !.converted=converted]
    /\ UNCHANGED baseVars

OpenSmithAccount ==
    /\ origin.stage = "idle" /\ phase = "placing" /\ source = "forge"
    /\ entries = <<>> /\ context = "supported" /\ environment = "standard"
    /\ \E held, wallet, prior, old, debit \in 1..2 :
       origin' = [OriginIdle EXCEPT !.stage="quoted", !.path="smith", !.accessible=TRUE,
                      !.held=held, !.wallet=wallet, !.prior=prior, !.guard=old, !.debit=debit]
    /\ UNCHANGED baseVars

CommitPaidSmith ==
    /\ origin.stage = "quoted"
    /\ (origin.guard <= origin.held \/ SkipTemperGuard)
    /\ (origin.debit <= origin.held \/ SkipTemperDebit)
    /\ (origin.prior + 1 <= origin.wallet \/ ReuseWorkshopFunds)
    /\ origin' = [origin EXCEPT !.stage="paid"]
    /\ UNCHANGED baseVars

ReviewSurvivor ==
    /\ origin.stage = "settled"
    /\ LET p == IF origin.lane = "first" THEN RewardInputs
                ELSE [RewardInputs EXCEPT !.kind="weighted", !.threshold=2000]
       IN CASE origin.converted -> ReplayAffixes("standard",NoInputs)
            [] origin.lane = "ordinary" -> ReplayAffixes("difficulty-multiplier",NoInputs)
            [] OTHER -> ReplayAffixes("equipment-reward",p)
    /\ origin' = [origin EXCEPT !.stage = "reviewed"]
Next == (origin.stage = "idle" /\ UNCHANGED origin /\
          ((stone.stage = "idle" /\ UNCHANGED stone /\ CoreNext)
           \/ StoneDeposit \/ StoneAppend \/ StoneMature \/ StoneReturn \/ StoneRedeposit \/ StoneCancel
           \/ (stone.stage \in {"returned","cancelled"} /\ UNCHANGED vars)))
        \/ (stone.stage = "idle" /\ UNCHANGED stone /\
            (PickOrdinaryScroll \/ MergeToChallenge \/ AdmitMissionEnemy \/ IssueFirstReward
             \/ IssueSecondReward \/ IssueOrdinaryDrop \/ PublicSettlement \/ ReviewSurvivor
             \/ OpenSmithAccount \/ CommitPaidSmith
             \/ StartCampaignCore \/ IssueCampaignCore \/ ReviewCampaignCore))
        \/ (origin.stage \in {"paid","quoted","settled","reviewed","core-slot","core-issued"} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

PublicUsesAllSiblingSlots == origin.path = "scroll" /\ origin.stage \in {"settled","reviewed"} => origin.prefix
PublicSurvivorMatchesSelection == origin.stage = "settled" => origin.selected = origin.converted
CoreRequiresNormalPlacement == origin.path = "core" => origin.normal
TemperChecksOriginalSlot == origin.stage = "paid" => origin.guard <= origin.held
TemperFundsNormalizedSlot == origin.stage = "paid" => origin.debit <= origin.held
WorkshopSpendingIsCumulative == origin.stage = "paid" => origin.prior + 1 <= origin.wallet
OrdinaryIssuanceRequiresBothRolls == origin.path = "scroll" => origin.rankOK /\ origin.chanceOK
ChallengeMergeRequiresDonor == origin.path = "scroll" /\ origin.stage # "issued" => origin.donorOK
IssuedMissionWasAccessible == origin.path # "none" => origin.accessible
CoreOriginOwnsItsPrefix == origin.path = "core" => origin.precedingSlots
CoreGradeComesFromCollection ==
    origin.path = "core" /\ origin.stage \in {"core-issued", "reviewed"} => origin.finalGrade = origin.groupGrade
CoreMenusRequireCumulativeFunds == soulOffers.spent <= soulOffers.budget
OrdinaryClockUsesCoupledRarity ==
    origin.stage = "ordinary-issued" => origin.clock - (IF origin.corrected /\ ~IgnoreSavedRankClock THEN 2 ELSE 0)
        = (IF origin.divine THEN 11 ELSE 10) + (IF origin.rolledPlus THEN 1 ELSE 0)
ForgeRequiresMenuAdmission == replay = "forge-issue" => ForgeAdmission(replayInputs)
ForgeRequiresNativeHeader == replay = "forge-issue" => replayInputs.header
SavedRankControlsReinforcement ==
    /\ (origin.stage = "ordinary-issued" => origin.clock =
        (IF origin.divine /\ ~DecoupleOrdinaryRarityTrial THEN 11 ELSE 10) + (IF origin.rolledPlus THEN 1 ELSE 0)
        + (IF origin.corrected THEN 2 ELSE 0))
    /\ (origin.stage = "first-issued" => origin.clock = 9 + (IF origin.corrected THEN 2 ELSE 0))
RewardClockIsContinuous == origin.stage = "second-issued" =>
    origin.beforeSecond = 9 + (IF origin.corrected THEN 2 ELSE 0) /\
    origin.clock = origin.beforeSecond + 9 + (IF origin.secondCorrection THEN 2 ELSE 0)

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
    /\ replay \in (PositiveReplays \cup UnverifiedReplays \cup {"unchecked","stone-return","constraints"})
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
UncertainRecordIsNeverNatural ==
    verdict = "natural" =>
        IF replay = "constraints" THEN context = "supported" ELSE HasRouteEvidence
MissingSkillStateIsNeverNatural == verdict = "natural" => HasSkillEvidence
WeightColumnMatchesSlot ==
    /\ \A i \in DOMAIN entries : WeightColumn(i) = NativeWeightColumn(i)
    /\ \A i \in DOMAIN entries : InWeightColumn(entries[i], i)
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
    replay \in GraceReplays =>
        /\ source = "enemy"
        /\ dropGrace.outcome \in {"preferred", "fallback"}
        /\ dropGrace.draws = 1
CrucibleScrollRequiresJointRegion == replay = "crucible-scroll" => JointRegion(replayInputs)
RewardRequiresReachableInputs == replay \in RewardReplays => EligibleReward(replayInputs)
PostRequiresVerifiedTransition == replay \in PostReplays => PostGuard(replay,replayInputs,FALSE,FALSE,FALSE,FALSE)
ReplayChecksNativeFields == replay = "field-mismatch" => verdict = "unverified"
UnboundOverrideIsPending == replay = "unbound-override" => verdict = "unverified"
ConstructorOnlyIsPending == replay = "constructor-only" => verdict = "unverified"
SourceHeaderIsBound == replay = "header-mismatch" => verdict = "unverified"
NaturalRequiresValidReview ==
    verdict = "natural" => replay \in PositiveReplays \cup {"stone-return","constraints"}
StaticApprovalRequiresMatchingValue ==
    verdict = "natural" /\ replay = "constraints" => StaticValueMatches(replayInputs)
SourceBonusRequiresDrop == replay \in {"source-bonus", "source-bonus-and-difficulty"} => source = "enemy"
DifficultyPromotionRequiresDrop == replay \in DifficultyPromotions => source = "enemy"
SoulCounterTracksActions ==
    soulOffers.counter = soulOffers.refreshes + (IF soulOffers.stage = "applied" THEN 1 ELSE 0)
RefreshKeepsAffix ==
    soulOffers.refreshes > 0 /\ soulOffers.stage # "applied" => entries[5] = soulOffers.beforeRefresh
=============================================================================
