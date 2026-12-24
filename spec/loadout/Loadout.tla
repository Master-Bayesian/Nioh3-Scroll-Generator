----------------------------- MODULE Loadout -----------------------------
EXTENDS Naturals
CONSTANTS Pin, SaveOnly, Once, Decoded, Scope, Fence
VARIABLES phase, source, reviewed, live, opaque, commits, touched, bypass
vars == <<phase, source, reviewed, live, opaque, commits, touched, bypass>>
Init == /\ phase = "idle" /\ source = 0 /\ reviewed = 0
        /\ live = FALSE /\ opaque = FALSE /\ commits = 0
        /\ touched = FALSE /\ bypass = FALSE
\* Index/detail captures bind a generation. Review is a closed save-only import.
Read == /\ phase = "idle" /\ phase' = "view"
        /\ live' \in BOOLEAN
        /\ UNCHANGED <<source, reviewed, opaque, commits, touched, bypass>>
Review == /\ phase = "view" /\ (~live \/ ~SaveOnly)
          /\ opaque' \in BOOLEAN /\ (~opaque' \/ ~Decoded)
          /\ phase' = "review" /\ reviewed' = source
          /\ UNCHANGED <<live, source, commits, touched, bypass>>
\* Only a revalidated subset reaches plan_character_edit or plan_install_many.
Prepare == /\ phase = "review" /\ phase' = "prepared"
           /\ source' \in {0,1} /\ (~Pin \/ source' = reviewed)
           /\ UNCHANGED <<reviewed, live, opaque, commits, touched, bypass>>
\* Existing SavePlan commit, including the lost-response case.
Commit == /\ (phase = "prepared" \/ (phase = "unknown" /\ ~Once))
          /\ commits < 2 /\ commits' = commits + 1
          /\ phase' \in {"unknown", "done", "refused"}
          /\ touched' = ~Scope
          /\ UNCHANGED <<source, reviewed, live, opaque, bypass>>
\* save.operation observes the same receipt. Acknowledgement requires refresh.
Recover == /\ phase = "unknown" /\ phase' \in {"done","refused","unknown"}
           /\ UNCHANGED <<source, reviewed, live, opaque, commits, touched, bypass>>
Refresh == /\ (phase \in {"done","refused","view","review","prepared"} \/ (phase = "unknown" /\ ~Fence))
           /\ bypass' = (phase = "unknown") /\ phase' = "idle"
           /\ source' = 1 - source /\ commits' = 0
           /\ UNCHANGED <<reviewed, live, opaque, touched>>
Next == Read \/ Review \/ Prepare \/ Commit \/ Recover \/ Refresh
Spec == Init /\ [][Next]_vars
SameReviewedSource == phase = "prepared" => source = reviewed
NoRuntimeMutation == live => commits = 0
NoDuplicateCommit == commits <= 1
NoOpaqueImport == ~opaque
UnchangedUnselected == ~touched
RecoveryBlocksWrite == ~bypass
=============================================================================
