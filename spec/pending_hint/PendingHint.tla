------------------------ MODULE PendingHint ------------------------
EXTENDS Naturals
CONSTANTS ConsultJournal, KeepUuid, Passive, RequireChoice

VARIABLES page, local, journal, observed, canDispatch, released, recoveries, authorized, original
vars == <<page, local, journal, observed, canDispatch, released, recoveries, authorized, original>>
Journal == {"none","pending","verified","unverified"}
Init == /\ page = "open" /\ observed = "none" /\ recoveries = 0 /\ authorized = FALSE
        /\ released = FALSE /\ canDispatch = FALSE
        /\ \/ journal = "unverified" /\ local = "equipment"
           \/ journal \in {"pending","none"} /\ local \in {"malformed","absent","title"}
        /\ original = local
Check == /\ page = "open" /\ page' = "read"
         /\ observed' = IF ConsultJournal \/ journal # "pending" THEN journal ELSE "none"
         /\ local' = IF local = "malformed" THEN
                      (IF observed' = "pending" THEN "title" ELSE "absent")
                    ELSE IF local = "title" /\ journal = "none" /\ ~KeepUuid THEN "absent"
                    ELSE local
         /\ canDispatch' = (observed' = "none" /\ local' = "absent")
         /\ recoveries' = IF Passive THEN recoveries ELSE 1
         /\ UNCHANGED <<journal, released, authorized, original>>
Remount == /\ page = "read" /\ page' = "open" /\ canDispatch' = FALSE
           /\ UNCHANGED <<local, journal, observed, released, recoveries, authorized, original>>
Drop == /\ page = "read" /\ journal = "unverified"
        /\ \E consent \in BOOLEAN :
            /\ (consent \/ ~RequireChoice)
            /\ released' = consent
            /\ local' = "absent" /\ canDispatch' = TRUE /\ page' = "done"
        /\ UNCHANGED <<journal, observed, recoveries, authorized, original>>
Recover == /\ page = "read" /\ observed \in {"pending","none"}
           /\ (local = "title" \/ observed = "pending")
           /\ recoveries' = 1 /\ authorized' = TRUE
           /\ journal' = "verified" /\ page' = "done" /\ local' = "absent"
           /\ canDispatch' = TRUE
           /\ UNCHANGED <<observed, released, original>>
Next == Check \/ Remount \/ Drop \/ Recover
Spec == Init /\ [][Next]_vars
TypeOK == /\ page \in {"open","read","done"}
          /\ local \in {"absent","title","equipment","malformed"}
          /\ journal \in Journal /\ observed \in Journal
          /\ canDispatch \in BOOLEAN /\ released \in BOOLEAN /\ authorized \in BOOLEAN
          /\ recoveries \in 0..1
NoSilentRelease == journal = "unverified" /\ ~released => local = "equipment" /\ ~canDispatch
NoHiddenPending == journal = "pending" => ~canDispatch
PassiveStatus == ~authorized => recoveries = 0
KeepValid == (local = "title" /\ journal = "none") => ~canDispatch
PreserveUuid == (original = "title" /\ ~authorized) => local = "title"
=============================================================================
