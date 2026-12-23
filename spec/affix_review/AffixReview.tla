----------------------- MODULE AffixReview -----------------------
EXTENDS Naturals
CONSTANTS SkipEpoch, SkipPreview, SkipDirty
VARIABLES phase, epoch, ticket, match, writes, confirmed, dirty, preset, manual
vars == <<phase,epoch,ticket,match,writes,confirmed,dirty,preset,manual>>
defaults == <<dirty,preset,manual>>
receipt == <<match,writes,confirmed>>
Init == /\ phase = "draft" /\ epoch = 0 /\ ticket = 0
        /\ match = FALSE /\ writes = 0 /\ confirmed = FALSE
        /\ dirty = FALSE /\ preset = 0 /\ manual = 0
Start == /\ phase \in {"draft","cancelled","results"} /\ phase' = "starting"
         /\ ticket' = epoch /\ UNCHANGED <<epoch,receipt,defaults>>
Ack == /\ phase \in {"starting","cancelPending"}
       /\ phase' = IF phase = "starting" THEN "running" ELSE "cancelling"
       /\ UNCHANGED <<epoch,ticket,receipt,defaults>>
Cancel == /\ phase \in {"starting","running","results"}
          /\ phase' = CASE phase = "starting" -> "cancelPending"
                         [] phase = "running" -> "cancelling"
                         [] OTHER -> "cancelled"
          /\ UNCHANGED <<epoch,ticket,receipt,defaults>>
ChangeSource == /\ phase \notin {"prepared","uncertain","done"} /\ epoch < 2
                /\ epoch' = epoch + 1
                /\ phase' = IF phase = "adopted" THEN "draft" ELSE phase
                /\ UNCHANGED <<ticket,receipt,defaults>>
Complete == /\ phase \in {"running","cancelling"}
            /\ phase' = IF phase = "running" /\ (SkipEpoch \/ ticket = epoch)
                        THEN "results" ELSE "cancelled"
            /\ UNCHANGED <<epoch,ticket,receipt,defaults>>
Adopt == /\ phase = "results" /\ (SkipEpoch \/ ticket = epoch)
         /\ phase' = "adopted" /\ UNCHANGED <<epoch,ticket,receipt,defaults>>
Prepare == /\ phase = "adopted" /\ phase' = "prepared" /\ match' \in BOOLEAN
           /\ UNCHANGED <<epoch,ticket,writes,confirmed,defaults>>
Confirm == /\ phase = "prepared" /\ (SkipPreview \/ match)
           /\ phase' \in {"uncertain","done"} /\ writes' = writes + 1
           /\ confirmed' = TRUE /\ UNCHANGED <<epoch,ticket,match,defaults>>
Recover == /\ phase = "uncertain" /\ phase' = "done"
           /\ UNCHANGED <<epoch,ticket,receipt,defaults>>
Edit == /\ dirty' = TRUE /\ manual' \in 0..2 /\ preset' = manual'
        /\ UNCHANGED <<phase,epoch,ticket,receipt>>
Follow == /\ (SkipDirty \/ ~dirty) /\ preset' = epoch
          /\ UNCHANGED <<phase,epoch,ticket,receipt,dirty,manual>>
Reset == /\ dirty' = FALSE /\ preset' = epoch
         /\ UNCHANGED <<phase,epoch,ticket,receipt,manual>>
Next == Start \/ Ack \/ Cancel \/ ChangeSource \/ Complete \/ Adopt
        \/ Prepare \/ Confirm \/ Recover \/ Edit \/ Follow \/ Reset
Spec == Init /\ [][Next]_vars
OnlyCurrentJobCanAdopt == phase \in {"adopted","prepared","uncertain","done"} => ticket = epoch
NoExecutionWithoutMatchingPreview == writes > 0 => match
NoWriteFromSearch == writes = IF confirmed THEN 1 ELSE 0
ManualDefaultsAreSticky == dirty => preset = manual
=================================================================
