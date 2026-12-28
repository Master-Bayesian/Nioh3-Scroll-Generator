------------------------ MODULE UpdateOwnership ------------------------
EXTENDS Naturals
CONSTANTS IndependentDiscovery, GateDownload, InvalidateCandidate, RejectLate, CheckEligibility, ReadOnlyStatus, ExactConsent, ConsumeRequest, ReserveStage, CleanAndVerified, KeepProfile

VARIABLES phase, startup, selected, generation, candidate, release,
          late, consent, used, launch, source, destination, observed
vars == <<phase, startup, selected, generation, candidate, release,
          late, consent, used, launch, source, destination, observed>>
Channels == {"stable", "beta"}
Modes == {"system", "isolated"}
Other(c) == IF c = "stable" THEN "beta" ELSE "stable"
Phases == {"idle", "checking", "available", "downloading", "ready", "reserved", "launched"}
Init ==
    /\ phase = "idle" /\ startup = "starting"
    /\ selected \in Channels /\ generation = 0
    /\ candidate = 0 /\ release = "none" /\ late = 0
    /\ consent = "none" /\ used = 0 /\ launch = "none"
    /\ source \in Modes /\ destination = "none" /\ observed = "none"

Acknowledge ==
    /\ startup # "ready"
    /\ startup' \in {"noGame", "cleanup", "ready"}
    /\ UNCHANGED <<used,phase,selected,generation,candidate,release,late,consent,launch,source,destination,observed>>

Check ==
    /\ phase = "idle" /\ generation < 6
    /\ IndependentDiscovery \/ startup # "noGame"
    /\ phase' = "checking" /\ generation' = generation + 1
    /\ candidate' = generation' /\ release' = "none"
    /\ UNCHANGED <<used,startup,selected,late,consent,launch,source,destination,observed>>

Offer(r) ==
    /\ phase = "checking" /\ r \in Channels
    /\ CheckEligibility => (selected = "beta" \/ r = "stable")
    /\ phase' = "available" /\ release' = r
    /\ UNCHANGED <<used,startup,selected,generation,candidate,late,consent,launch,source,destination,observed>>

Download ==
    /\ phase = "available" /\ generation < 6
    /\ GateDownload => startup = "ready"
    /\ generation' = generation + 1 /\ candidate' = generation'
    /\ phase' = "downloading"
    /\ UNCHANGED <<used,startup,selected,release,late,consent,launch,source,destination,observed>>

Complete ==
    /\ phase = "downloading" /\ phase' = "ready"
    /\ UNCHANGED <<used,startup,selected,generation,candidate,release,late,consent,launch,source,destination,observed>>

Select ==
    /\ generation < 6 /\ phase # "launched"
    /\ ReserveStage => phase # "reserved"
    /\ selected' = Other(selected) /\ generation' = generation + 1
    /\ late' = IF phase \in {"checking", "downloading"} THEN candidate ELSE late
    /\ IF InvalidateCandidate \/ phase \notin {"available", "ready"}
       THEN /\ phase' = "idle" /\ candidate' = 0 /\ release' = "none"
       ELSE UNCHANGED <<used,phase,candidate,release>>
    /\ UNCHANGED <<used,startup,consent,launch,source,destination,observed>>

LateReply ==
    /\ late # 0 /\ phase \in {"checking", "downloading"}
    /\ RejectLate => late = generation
    /\ candidate' = late /\ late' = 0
    /\ UNCHANGED <<used,startup,phase,selected,generation,release,consent,launch,source,destination,observed>>

Observe ==
    /\ observed = "none" /\ phase = "idle"
    /\ observed' = selected
    /\ selected' = IF ReadOnlyStatus THEN selected ELSE Other(selected)
    /\ UNCHANGED <<used,startup,phase,generation,candidate,release,late,consent,launch,source,destination>>

Reserve(c) ==
    /\ phase = "ready" /\ c \in {"matching","wrongVersion","oldGeneration","otherChannel"}
    /\ ExactConsent => c = "matching"
    /\ generation < 6 /\ used' = generation
    /\ generation' = IF ConsumeRequest THEN generation + 1 ELSE generation
    /\ candidate' = generation'
    /\ phase' = "reserved" /\ consent' = c
    /\ UNCHANGED <<startup,selected,release,late,launch,source,destination,observed>>

CloseFailed ==
    /\ phase = "reserved"
    /\ phase' = "ready" /\ consent' = "none"
    /\ UNCHANGED <<used,startup,selected,generation,candidate,release,late,launch,source,destination,observed>>

Launch(result) ==
    /\ phase = "reserved" /\ result \in {"clean","busy","changed"}
    /\ CleanAndVerified => result = "clean"
    /\ phase' = "launched" /\ launch' = result
    /\ destination' = IF KeepProfile THEN source ELSE "isolated"
    /\ UNCHANGED <<used,startup,selected,generation,candidate,release,late,consent,source,observed>>

Next == Acknowledge \/ Check \/ (\E r \in Channels : Offer(r)) \/ Download \/ Complete
     \/ Select \/ LateReply \/ Observe \/ (\E c \in {"matching","wrongVersion","oldGeneration","otherChannel"} : Reserve(c))
     \/ CloseFailed \/ (\E result \in {"clean","busy","changed"} : Launch(result))

TypeOK == /\ phase \in Phases /\ startup \in {"starting","noGame","cleanup","ready"}
          /\ selected \in Channels /\ generation \in 0..6 /\ candidate \in 0..6 /\ late \in 0..6 /\ used \in 0..6
          /\ release \in Channels \cup {"none"} /\ source \in Modes /\ destination \in Modes \cup {"none"}
          /\ observed \in Channels \cup {"none"}
          /\ consent \in {"none","matching","wrongVersion","oldGeneration","otherChannel"}
          /\ launch \in {"none","clean","busy","changed"}
DiscoveryAvailable == phase = "idle" /\ generation < 6 => ENABLED Check
StartupRequired == phase \in {"downloading","ready","reserved","launched"} => startup = "ready"
CurrentOwner == phase # "idle" => candidate = generation
EligibleRelease == selected = "stable" => release # "beta"
NoImplicitSelection == generation = 0 /\ observed # "none" => observed = selected
ReviewedOnly == phase \in {"reserved","launched"} => consent = "matching"
InstallReserved == consent # "none" => phase \in {"reserved","launched"}
FreshRequest == phase = "ready" => generation > used
VerifiedClose == phase = "launched" => launch = "clean"
Continuity == phase = "launched" => destination = source

Spec == Init /\ [][Next]_vars
=============================================================================
