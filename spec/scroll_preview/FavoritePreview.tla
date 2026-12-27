---- MODULE FavoritePreview ----
\* One historical PC3 item across a refresh, removal or change of generation.
EXTENDS Naturals
CONSTANTS UseStaleCache, AcceptLate, AcceptWrongProfile
VARIABLES phase, owner, flight, displayed, cart

vars == <<phase, owner, flight, displayed, cart>>
Owners == {"first", "next", "removed"}
Init ==
  /\ phase = "waiting" /\ owner = "first" /\ flight = "none"
  /\ displayed = "none"
  /\ cart = "none"

Open ==
  /\ phase \in {"waiting", "unavailable"} /\ owner # "removed" /\ flight = "none"
  /\ flight' = owner /\ phase' = "refreshing"
  /\ displayed' = IF UseStaleCache THEN "old" ELSE "none"
  /\ UNCHANGED <<owner, cart>>

Replace ==
  /\ owner = "first" /\ cart = "none"
  /\ owner' \in {"next", "removed"}
  /\ phase' = "waiting" /\ displayed' = "none"
  /\ UNCHANGED <<flight, cart>>

Resolve(matched) ==
  /\ flight # "none"
  /\ IF flight = owner \/ AcceptLate
     THEN IF matched \/ AcceptWrongProfile
          THEN /\ phase' = "refreshed"
               /\ displayed' = IF matched THEN flight ELSE "wrong"
          ELSE /\ phase' = "unavailable" /\ displayed' = "none"
     ELSE UNCHANGED <<phase, displayed>>
  /\ flight' = "none"
  /\ UNCHANGED <<owner, cart>>

Add ==
  /\ phase = "refreshed"
  /\ cart' = displayed
  /\ UNCHANGED <<owner, displayed, phase, flight>>

Next == Open \/ Replace \/ Resolve(TRUE) \/ Resolve(FALSE) \/ Add
Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ phase \in {"waiting", "refreshing", "refreshed", "unavailable"}
  /\ owner \in Owners
  /\ flight \in {"first", "next", "none"}
  /\ displayed \in {"none", "first", "next", "wrong", "old"}
  /\ cart \in {"none", "first", "next", "wrong", "old"}
NoStaleDisplay == displayed # "old"
CurrentOwner == displayed \in {"first","next"} => displayed = owner
ProfileMatched == displayed # "wrong"
OnlyExplicitAdd == cart # "none" => (cart = owner /\ phase = "refreshed")
====
