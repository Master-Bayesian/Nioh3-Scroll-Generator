------------------------ MODULE VisualAddonLiveSync -------------------------
EXTENDS Naturals

CONSTANT InvalidateOnFailure

Processes == {1, 2}
Generations == 1..3
None == [generation |-> 0, process |-> 0]
Tickets == [generation : Generations, process : Processes]

VARIABLES process, published, ack, expected, savedOnly
vars == <<process, published, ack, expected, savedOnly>>

Init ==
    /\ process \in Processes
    /\ published = None /\ ack = None /\ expected = None
    /\ savedOnly = FALSE

\* The writer publishes an even generation and binds it to a process instance.
Publish ==
    /\ published.generation < 3
    /\ published' = [generation |-> published.generation + 1, process |-> process]
    /\ expected' = published'
    /\ ack' = None
    /\ savedOnly' = FALSE
    /\ UNCHANGED process

\* A disk save with a failed publish leaves the mapping and its ack untouched.
PublishFails ==
    /\ expected' = IF InvalidateOnFailure THEN None ELSE expected
    /\ savedOnly' = TRUE
    /\ UNCHANGED <<process, published, ack>>

\* The add-on can only acknowledge a publish targeted to its own instance.
Acknowledge ==
    /\ published.process = process
    /\ ack' = published
    /\ UNCHANGED <<process, published, expected, savedOnly>>

Restart ==
    /\ process' \in Processes \ {process}
    /\ UNCHANGED <<published, ack, expected, savedOnly>>

Next == Publish \/ PublishFails \/ Acknowledge \/ Restart
Spec == Init /\ [][Next]_vars

\* Status::Acknowledged requires a ticket and a matching mapping observation.
ReportsAcknowledged ==
    /\ expected \in Tickets
    /\ expected.process = process
    /\ ack = published /\ ack.process = process
    /\ ack.generation >= expected.generation

TypeOK ==
    /\ process \in Processes
    /\ published \in Tickets \cup {None}
    /\ ack \in Tickets \cup {None}
    /\ expected \in Tickets \cup {None}
    /\ savedOnly \in BOOLEAN

NoStaleAcknowledgement == savedOnly => ~ReportsAcknowledged
=============================================================================
