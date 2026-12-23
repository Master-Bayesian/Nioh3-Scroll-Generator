----------------------- MODULE AffixReview -----------------------
EXTENDS Naturals
CONSTANTS SkipEpoch, SkipPreview, SkipDirty, SkipOwner, SkipProgress, SkipReview, SearchWrites
VARIABLES passes, advanced, phase, epoch, ticket, match, writes, confirmed, dirty, preset, manual
vars == <<passes,advanced,phase,epoch,ticket,match,writes,confirmed,dirty,preset,manual>>
defaults == <<dirty,preset,manual>>
receipt == <<match,writes,confirmed>>
Init == /\ passes = 0 /\ advanced = FALSE /\ phase = "draft" /\ epoch = 0 /\ ticket = 0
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
ChangeSource == /\ phase \notin {"prepared","invalid","uncertain","done"} /\ epoch < 2
                /\ epoch' = epoch + 1
                /\ phase' = IF phase = "adopted" THEN "draft" ELSE phase
                /\ UNCHANGED <<ticket,receipt,defaults>>
Complete == /\ phase \in {"running","cancelling","auto"}
            /\ phase' = IF phase \in {"running","auto"} /\ (SkipEpoch \/ ticket = epoch)
                        THEN "results" ELSE "cancelled"
            /\ writes' = IF SearchWrites THEN 1 ELSE writes
            /\ UNCHANGED <<epoch,ticket,match,confirmed,defaults>>
Adopt == /\ phase = "results" /\ (SkipEpoch \/ ticket = epoch)
         /\ phase' = "adopted" /\ UNCHANGED <<epoch,ticket,receipt,defaults>>
Prepare == /\ phase = "adopted" /\ phase' = "prepared" /\ match' \in BOOLEAN
           /\ UNCHANGED <<epoch,ticket,writes,confirmed,defaults>>
Confirm == /\ ((phase = "prepared" /\ (SkipPreview \/ match)) \/ (SkipReview /\ phase = "invalid"))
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
Queue == /\ phase = "adopted" /\ phase' = "queued"
         /\ UNCHANGED <<epoch,ticket,receipt,defaults>>
Plan == /\ phase = "queued" /\ (SkipOwner \/ ticket = epoch)
        /\ phase' = "prepared" /\ match' = TRUE
        /\ UNCHANGED <<epoch,ticket,writes,confirmed,defaults>>
LoseReview == /\ phase = "prepared" /\ phase' = "invalid"
              /\ match' = FALSE /\ UNCHANGED <<epoch,ticket,writes,confirmed,defaults>>
Auto == /\ phase = "results" /\ ticket = epoch
        /\ (SkipProgress \/ (advanced /\ passes < 8)) /\ passes < 9
        /\ phase' = "auto" /\ passes' = passes + 1
        /\ UNCHANGED <<advanced,epoch,ticket,receipt,defaults>>
Next == \/ ((Ack \/ Cancel \/ ChangeSource \/ Adopt \/ Queue \/ Plan \/ LoseReview
             \/ Prepare \/ Confirm \/ Recover \/ Edit \/ Follow \/ Reset)
             /\ UNCHANGED <<passes,advanced>>)
        \/ (Start /\ passes' = 0 /\ advanced' = FALSE)
        \/ (Complete /\ advanced' \in BOOLEAN /\ UNCHANGED passes)
        \/ Auto
Spec == Init /\ [][Next]_vars
OnlyCurrentJobCanAdopt == phase \in {"adopted","prepared","uncertain","done"} => ticket = epoch
AutoRequiresProgress == phase = "auto" => advanced /\ passes <= 8
NoExecutionWithoutMatchingPreview == writes > 0 => match
NoWriteFromSearch == writes = IF confirmed THEN 1 ELSE 0
ManualDefaultsAreSticky == dirty => preset = manual
=================================================================
