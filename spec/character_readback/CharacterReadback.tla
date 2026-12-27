------------------------ MODULE CharacterReadback ------------------------
EXTENDS Naturals
CONSTANTS BindReceipt, KeepOutcome, ReadOnly, KeepDraft, BlockStale, BindDraft

VARIABLES phase, receipt, reported, writes, draft, expected, editable, retargeted
vars == <<phase, receipt, reported, writes, draft, expected, editable, retargeted>>
Outcomes == {"verified", "rejected", "uncertain"}
Init == /\ phase = "ready" /\ receipt = "none" /\ reported = "none"
        /\ writes = 0 /\ editable = TRUE /\ retargeted = FALSE /\ draft = 702 /\ expected = 702
Issue == /\ phase = "ready" /\ phase' = "await" /\ writes' = 1 /\ editable' = FALSE
         /\ UNCHANGED <<receipt, reported, draft, expected, retargeted>>
Edit == /\ phase \in {"await","read"} /\ expected = 702
        /\ expected' = 704 /\ draft' = 704
        /\ UNCHANGED <<phase, receipt, reported, writes, editable, retargeted>>
Reply == /\ phase = "await" /\ phase' = "read"
         /\ \E r \in Outcomes, same \in BOOLEAN :
            /\ receipt' = IF same THEN r ELSE "uncertain"
            /\ reported' = IF BindReceipt THEN receipt' ELSE r
         /\ UNCHANGED <<draft, expected, editable, retargeted, writes>>
Fail == /\ phase = "read" /\ phase' = "failed" /\ editable' = ~BlockStale
        /\ reported' = IF KeepOutcome THEN reported ELSE "readError"
        /\ UNCHANGED <<draft, expected, receipt, writes, retargeted>>
Retry == /\ phase = "failed" /\ phase' = "read" /\ writes' = IF ReadOnly THEN writes ELSE 2
         /\ UNCHANGED <<receipt, reported, draft, expected, editable, retargeted>>
Snapshot == /\ phase = "read"
            /\ \E same \in BOOLEAN :
               /\ phase' = IF same THEN "current" ELSE "review"
               /\ retargeted' = (~same /\ ~BindDraft)
               /\ editable' = same
            /\ draft' = IF KeepDraft THEN draft ELSE 500
            /\ UNCHANGED <<receipt, reported, writes, expected>>
Next == Issue \/ Edit \/ Reply \/ Fail \/ Retry \/ Snapshot
Spec == Init /\ [][Next]_vars
TypeOK == /\ phase \in {"ready","await","read","failed","current","review"}
          /\ receipt \in Outcomes \cup {"none"} /\ reported \in Outcomes \cup {"none","readError"}
          /\ writes \in 0..2 /\ draft \in {500,702,704} /\ expected \in {702,704}
          /\ editable \in BOOLEAN /\ retargeted \in BOOLEAN
ReceiptIsAuthoritative == receipt = reported
NoReplay == writes <= 1
NoLostDraft == draft = expected
NoStaleEdit == editable => phase \in {"ready","current"}
NeverReassign == ~retargeted
=============================================================================
