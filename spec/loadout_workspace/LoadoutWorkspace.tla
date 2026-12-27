------------------------ MODULE LoadoutWorkspace ------------------------
EXTENDS Naturals
CONSTANTS TieSelection, BindGeneration, CheckReadback, KeepInWindow, RespectOwner, ConfirmExit, PreserveRows

VARIABLES page, selected, detail, request, late, stale, exported,
          phase, memory, durable, prior, foreign, overwritten, consent
vars == <<page, selected, detail, request, late, stale, exported,
          phase, memory, durable, prior, foreign, overwritten, consent>>
view == <<selected, detail, request, late, stale, exported>>
disk == <<phase, memory, durable, prior, foreign, overwritten, consent>>
Rows == {"active","preset","draft"}
Init == /\ page = "inspect" /\ selected = "active" /\ detail = "active"
        /\ request = FALSE /\ late = FALSE /\ stale = FALSE /\ exported = "none"
        /\ phase = "saved" /\ memory = FALSE /\ durable = FALSE
        /\ prior = TRUE /\ foreign = FALSE /\ overwritten = FALSE /\ consent = FALSE
ReadPreset == /\ page = "inspect" /\ ~request /\ selected # "preset"
              /\ selected' = "preset" /\ request' = TRUE /\ detail' = "none"
              /\ late' = FALSE /\ UNCHANGED <<page, stale, exported, disk>>
SelectDraft == /\ page = "inspect" /\ selected # "draft"
               /\ selected' = "draft" /\ late' = request /\ detail' = IF TieSelection THEN "draft" ELSE detail
               /\ UNCHANGED <<page,request,stale,exported,disk>>
DetailReply == /\ page = "inspect" /\ request
               /\ detail' = IF late /\ BindGeneration THEN detail ELSE "preset"
               /\ stale' = (late /\ ~BindGeneration)
               /\ request' = FALSE /\ late' = FALSE
               /\ UNCHANGED <<page,selected,exported,disk>>
DeleteDraft == /\ page = "inspect" /\ selected = "draft"
               /\ selected' = "active" /\ detail' = IF TieSelection THEN "active" ELSE detail
               /\ UNCHANGED <<page,request,late,stale,exported,disk>>
Export == /\ page = "inspect" /\ detail # "none"
          /\ exported' = IF selected = "draft" THEN "draft" ELSE detail
          /\ page' = "exported"
          /\ UNCHANGED <<selected,detail,request,late,stale,disk>>
Edit == /\ page = "inspect" /\ selected = "draft"
        /\ page' = "cache" /\ phase' = "dirty" /\ memory' = TRUE
        /\ foreign' \in BOOLEAN
        /\ UNCHANGED <<view,durable,prior,overwritten,consent>>
Save == /\ page = "cache" /\ phase \in {"dirty","failed"}
        /\ phase' = "saving"
        /\ UNCHANGED <<page,view,memory,durable,prior,foreign,overwritten,consent>>
ReadBack == /\ page = "cache" /\ phase = "saving"
            /\ \E available \in BOOLEAN :
                 /\ durable' = (available /\ (~foreign \/ ~RespectOwner))
                 /\ phase' = IF durable' \/ ~CheckReadback THEN "saved" ELSE "failed"
                 /\ overwritten' = (foreign /\ durable')
                 /\ prior' = (prior /\ (~durable' \/ PreserveRows))
            /\ UNCHANGED <<page,view,memory,foreign,consent>>
Remount == /\ page = "cache" /\ phase = "failed"
           /\ memory' = KeepInWindow
           /\ UNCHANGED <<page,view,phase,durable,prior,foreign,overwritten,consent>>
Exit == /\ page = "cache" /\ phase \in {"saved","failed"}
        /\ consent' \in BOOLEAN
        /\ (phase = "saved" \/ consent' \/ ~ConfirmExit)
        /\ page' = "closed"
        /\ UNCHANGED <<view,phase,memory,durable,prior,foreign,overwritten>>
Next == ReadPreset \/ SelectDraft \/ DetailReply \/ DeleteDraft \/ Export \/ Edit \/ Save \/ ReadBack \/ Remount \/ Exit
Spec == Init /\ [][Next]_vars
TypeOK == /\ page \in {"inspect","cache","exported","closed"}
          /\ selected \in Rows /\ detail \in Rows \cup {"none"} /\ exported \in Rows \cup {"none"}
          /\ phase \in {"saved","dirty","saving","failed"}
          /\ {request,late,stale,memory,durable,prior,foreign,overwritten,consent} \subseteq BOOLEAN
ExportMatchesSelection == page = "exported" => exported = selected
IgnoreStaleReply == ~stale
ConfirmedPersistence == page \in {"cache","closed"} /\ phase = "saved" => durable
PreserveUnsaved == page = "cache" /\ phase = "failed" => memory
NoLostUpdate == ~overwritten
GuardUnsavedExit == page = "closed" /\ phase = "failed" => consent
PriorRowsSurvive == prior
=============================================================================
