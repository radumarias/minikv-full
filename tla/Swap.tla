-------------------------------- MODULE Swap --------------------------------
(* Many clients want to swap the same value for their own, and only one may win. It is the plan for `swap` in
   crates/minikv/src/nodes/. How a leader is chosen and how a folder is lost is in Nodes.tla. This model has only as
   much of the first as is needed, and nothing of the second.

   There is one key. It is free at first, and a swap from "free" makes it taken. The leader finds out by itself whether it is
   free. For that it goes by its whole log, also by what isn't decided yet: if a write in front of the swap is there in
   the end, the swap is behind it, and if it isn't, the swap isn't there either. If the key is taken in its log, the answer
   is "no". But the log may still be wrong, and there may be a newer leader. So "no" waits like a get until everything in the log is
   decided, and until more than half have said since the question that they know no newer term. *)
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS Nodes, MaxTerm, MaxLog,
          Mistake   \* "none", or one that the checker has to find: "goes by what is decided", "no at once", "no alone"

VARIABLES term, voted, log, role, voices, haves, shown, asked
vars == <<term, voted, log, role, voices, haves, shown, asked>>

Nobody == "nobody"
Quorum == Cardinality(Nodes) \div 2 + 1
(* A write in the log: the term of its leader, and whether it is a swap that worked. The others are the first ones of a term. *)
End(l) == <<IF l = <<>> THEN 0 ELSE l[Len(l)].term, Len(l)>>
Behind(a, b) == a[1] < b[1] \/ (a[1] = b[1] /\ a[2] < b[2])
IsPrefix(a, b) == Len(a) <= Len(b) /\ SubSeq(b, 1, Len(a)) = a
Swaps(l) == {n \in 1..Len(l) : l[n].swap}
NoOne == [on |-> FALSE, at |-> 0, least |-> 0, by |-> {}]

Init ==
  /\ term = [n \in Nodes |-> 0]
  /\ voted = [n \in Nodes |-> Nobody]
  /\ log = [n \in Nodes |-> <<>>]
  /\ role = [n \in Nodes |-> "follower"]
  /\ voices = {}
  /\ haves = {}
  /\ shown = <<>>                      \* the longest log from which somebody got an answer
  /\ asked = [n \in Nodes |-> NoOne]   \* somebody at this leader waits for a "no"

Stand(n) ==
  /\ role[n] # "leader" /\ term[n] < MaxTerm
  /\ term' = [term EXCEPT ![n] = @ + 1]
  /\ voted' = [voted EXCEPT ![n] = n]
  /\ role' = [role EXCEPT ![n] = "candidate"]
  /\ asked' = [asked EXCEPT ![n] = NoOne]
  /\ UNCHANGED <<log, voices, haves, shown>>

(* A term that n sees: a higher one makes it a follower there, and whoever waits has to ask again. *)
Seen(n, t) ==
  /\ term' = [term EXCEPT ![n] = IF t > @ THEN t ELSE @]
  /\ role' = [role EXCEPT ![n] = IF t > term[n] THEN "follower" ELSE @]

Vote(n, c) ==
  /\ n # c /\ role[c] = "candidate"
  /\ term[c] > term[n] \/ (term[c] = term[n] /\ voted[n] = Nobody)
  /\ ~Behind(End(log[c]), End(log[n]))
  /\ Seen(n, term[c])
  /\ voted' = [voted EXCEPT ![n] = c]
  /\ voices' = voices \cup {[from |-> n, to |-> c, term |-> term[c]]}
  /\ asked' = [asked EXCEPT ![n] = IF term[c] > term[n] THEN NoOne ELSE @]
  /\ UNCHANGED <<log, haves, shown>>

Lead(n) ==
  /\ role[n] = "candidate" /\ Len(log[n]) < MaxLog
  /\ Cardinality({v.from : v \in {v \in voices : v.to = n /\ v.term = term[n]}} \cup {n}) >= Quorum
  /\ role' = [role EXCEPT ![n] = "leader"]
  /\ log' = [log EXCEPT ![n] = Append(@, [term |-> term[n], swap |-> FALSE])]
  /\ UNCHANGED <<term, voted, voices, haves, shown, asked>>

(* n takes the first `len` writes of the leader's log. The answer also says that n knew no newer term when a question came. *)
Take(n, l, len) ==
  /\ n # l /\ role[l] = "leader" /\ term[l] >= term[n]
  /\ Seen(n, term[l])
  /\ voted' = [voted EXCEPT ![n] = IF term[l] > term[n] THEN Nobody ELSE @]
  /\ LET sent == SubSeq(log[l], 1, len) IN log' = [log EXCEPT ![n] = IF IsPrefix(sent, @) THEN @ ELSE sent]
  \* Only the longest one counts, so the others are left out.
  /\ LET other(h) == ~(h.from = n /\ h.to = l /\ h.term = term[l])
         best == {h.len : h \in {h \in haves : ~other(h)}} \cup {len}
     IN haves' = {h \in haves : other(h)} \cup {[from |-> n, to |-> l, term |-> term[l], len |-> CHOOSE m \in best : \A o \in best : o <= m]}
  /\ asked' = [m \in Nodes |-> IF m = l /\ asked[l].on THEN [asked[l] EXCEPT !.by = @ \cup {n}]
                               ELSE IF m = n /\ term[l] > term[n] THEN NoOne ELSE asked[m]]
  /\ UNCHANGED <<voices, shown>>

IsHeld(n, len) == Cardinality({h.from : h \in {h \in haves : h.to = n /\ h.term = term[n] /\ h.len >= len}} \cup {n}) >= Quorum
(* How far n knows that its log is decided. *)
Decided(n) == {len \in 1..Len(log[n]) : \E end \in len..Len(log[n]) : IsHeld(n, end) /\ log[n][end].term = term[n]}

(* What somebody was told has to stay so. *)
Show(l) ==
  /\ Assert(IsPrefix(l, shown) \/ IsPrefix(shown, l), "somebody was told something that is different now")
  /\ shown' = IF Len(l) > Len(shown) THEN l ELSE shown

(* A swap that works. *)
Swap(n) ==
  /\ role[n] = "leader" /\ Len(log[n]) < MaxLog
  /\ Swaps(log[n]) \cap (IF Mistake = "goes by what is decided" THEN Decided(n) ELSE 1..MaxLog) = {}
  /\ log' = [log EXCEPT ![n] = Append(@, [term |-> term[n], swap |-> TRUE])]
  /\ UNCHANGED <<term, voted, role, voices, haves, shown, asked>>

(* Its answer. *)
Ok(n, len) ==
  /\ role[n] = "leader" /\ len \in Decided(n) /\ Len(shown) < len
  /\ Show(SubSeq(log[n], 1, len))
  /\ UNCHANGED <<term, voted, log, role, voices, haves, asked>>

(* A swap that comes too late. What was shown before it came has to be in the log that its answer goes by. *)
AskLate(n) ==
  /\ role[n] = "leader" /\ ~asked[n].on /\ Swaps(log[n]) # {}
  /\ asked' = [asked EXCEPT ![n] = [on |-> TRUE, at |-> Len(log[n]), least |-> Len(shown), by |-> {}]]
  /\ UNCHANGED <<term, voted, log, role, voices, haves, shown>>

No(n) ==
  /\ role[n] = "leader" /\ asked[n].on
  /\ asked[n].at \in Decided(n) \/ Mistake = "no at once"
  /\ Cardinality(asked[n].by \cup {n}) >= Quorum \/ Mistake \in {"no at once", "no alone"}
  /\ Assert(asked[n].at >= asked[n].least, "a no goes by something old")
  /\ Show(SubSeq(log[n], 1, asked[n].at))
  /\ asked' = [asked EXCEPT ![n] = NoOne]
  /\ UNCHANGED <<term, voted, log, role, voices, haves>>

Next ==
  \/ \E n \in Nodes : Stand(n) \/ Lead(n) \/ Swap(n) \/ AskLate(n) \/ No(n)
  \/ \E n, m \in Nodes : Vote(n, m)
  \/ \E n, l \in Nodes, len \in 0..MaxLog : len <= Len(log[l]) /\ Take(n, l, len)
  \/ \E n \in Nodes, len \in 1..MaxLog : Ok(n, len)

Spec == Init /\ [][Next]_vars

(* Nobody makes the key free again, so only one swap from "free" can ever be among what somebody was told. *)
\* rule: N13 v2
OnlyOneWins == Cardinality(Swaps(shown)) <= 1

Same == Permutations(Nodes)
=====================================================================================================================
