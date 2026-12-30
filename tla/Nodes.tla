------------------------------- MODULE Nodes -------------------------------
(* Who decides what among the nodes of a group, and what is safe when. It is the plan for crates/minikv/src/nodes.rs,
   without times, clients and files.

   A term has at most one leader. The leader adds writes to its log and sends the log to the others. What more than half
   of the nodes hold, up to a write of the leader's own term, is decided. A node says ok only then.

   What is special here is a folder that is lost. Its node forgets for whom it voted and what it holds. So it asks all
   others first. It takes over the highest term that any of them knows and votes no more in that one, and it keeps the
   end of the longest log that any of them promised to hold as its floor: it helps nobody whose log ends before that. And
   the others forget what the node said in its earlier life before they answer (life and met).

   A write is known by its term and its place, because only one leader writes in a term. So a log is a sequence of terms.

   Messages: a question reaches another node at some moment or never, and the one who asked is still there with the same
   question then. If it isn't, that is as if the question had come earlier. Answers are kept in `voices` and `haves`. They can
   be late, come twice or never: they count from the moment when they were sent on, or never, and nobody has to count them. *)
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS Nodes, MaxTerm, MaxLog, MaxLost,
          Mistake   \* "none", or one that the checker has to find: "no floor", "votes again", "read alone", and with
                    \* MaxTerm = 4 and MaxLost = 0 also "old terms count"

VARIABLES term, voted, log, role, floor, life, met, answers, lost, voices, haves, decided, asked
vars == <<term, voted, log, role, floor, life, met, answers, lost, voices, haves, decided, asked>>

Nobody == "nobody"
Quorum == Cardinality(Nodes) \div 2 + 1
Max(a, b) == IF a > b THEN a ELSE b
(* The end of a log: the term of its last write, and its length. *)
End(l) == <<IF l = <<>> THEN 0 ELSE l[Len(l)], Len(l)>>
Behind(a, b) == a[1] < b[1] \/ (a[1] = b[1] /\ a[2] < b[2])
IsPrefix(a, b) == Len(a) <= Len(b) /\ SubSeq(b, 1, Len(a)) = a
(* How far a node promised to hold everything. *)
Promised(n) == IF Behind(End(log[n]), floor[n]) THEN floor[n] ELSE End(log[n])
NoGet == [on |-> FALSE, at |-> 0, least |-> 0, by |-> {}]

Init ==
  /\ term = [n \in Nodes |-> 0]
  /\ voted = [n \in Nodes |-> Nobody]
  /\ log = [n \in Nodes |-> <<>>]
  /\ role = [n \in Nodes |-> "follower"]          \* or "candidate", "leader", "empty": its folder is new
  /\ floor = [n \in Nodes |-> <<0, 0>>]
  /\ life = [n \in Nodes |-> 0]
  /\ met = [n \in Nodes |-> [m \in Nodes |-> 0]]  \* the life of m that n listens to
  /\ answers = [n \in Nodes |-> {}]               \* what the others told a node whose folder is new
  /\ lost = 0
  /\ voices = {}                                  \* every vote that was ever given
  /\ haves = {}                                   \* every "I have your log up to here"
  /\ decided = <<>>                               \* the longest log that got its ok
  /\ asked = [n \in Nodes |-> NoGet]              \* a get that this leader wants to answer

(* What n may count of what m said. *)
Listens(n, said) == met[n][said.from] = said.life

(* --- a leader is chosen ----------------------------------------------------------------------------------------- *)

Stand(n) ==
  /\ role[n] \in {"follower", "candidate"} /\ term[n] < MaxTerm
  /\ ~Behind(End(log[n]), floor[n])
  /\ term' = [term EXCEPT ![n] = @ + 1]
  /\ voted' = [voted EXCEPT ![n] = n]
  /\ role' = [role EXCEPT ![n] = "candidate"]
  /\ UNCHANGED <<log, floor, life, met, answers, lost, voices, haves, decided, asked>>

(* A term that n sees: a higher one makes it a follower there. *)
Seen(n, t) ==
  /\ term' = [term EXCEPT ![n] = Max(@, t)]
  /\ role' = [role EXCEPT ![n] = IF t > term[n] THEN "follower" ELSE @]

(* n votes for c. *)
Vote(n, c) ==
  /\ n # c /\ role[c] = "candidate" /\ role[n] # "empty" /\ met[n][c] = life[c] /\ met[c][n] = life[n]
  /\ term[c] > term[n] \/ (term[c] = term[n] /\ (voted[n] = Nobody \/ Mistake = "votes again"))
  /\ ~Behind(End(log[c]), Promised(n))
  /\ Seen(n, term[c])
  /\ voted' = [voted EXCEPT ![n] = c]
  /\ voices' = voices \cup {[from |-> n, life |-> life[n], to |-> c, term |-> term[c]]}
  /\ UNCHANGED <<log, floor, life, met, answers, lost, haves, decided, asked>>

(* The first write of a leader says nothing but that a new term began. *)
Lead(n) ==
  /\ role[n] = "candidate" /\ Len(log[n]) < MaxLog
  /\ Cardinality({v.from : v \in {v \in voices : v.to = n /\ v.term = term[n] /\ Listens(n, v)}} \cup {n}) >= Quorum
  /\ role' = [role EXCEPT ![n] = "leader"]
  /\ log' = [log EXCEPT ![n] = Append(@, term[n])]
  /\ asked' = [asked EXCEPT ![n] = NoGet]
  /\ UNCHANGED <<term, voted, floor, life, met, answers, lost, voices, haves, decided>>

(* --- writes ------------------------------------------------------------------------------------------------------ *)

Write(n) ==
  /\ role[n] = "leader" /\ Len(log[n]) < MaxLog
  /\ log' = [log EXCEPT ![n] = Append(@, term[n])]
  /\ UNCHANGED <<term, voted, role, floor, life, met, answers, lost, voices, haves, decided, asked>>

(* n takes the first `len` writes of the leader's log. The real leader sends only what is missing. What n has
   already is not cut off. The answer also says that n knew no newer term when a get came. *)
Take(n, l, len) ==
  /\ n # l /\ role[l] = "leader" /\ role[n] # "empty" /\ met[n][l] = life[l] /\ met[l][n] = life[n]
  /\ term[l] >= term[n]
  /\ Seen(n, term[l])
  /\ voted' = [voted EXCEPT ![n] = IF term[l] > term[n] THEN Nobody ELSE @]
  /\ LET sent == SubSeq(log[l], 1, len) IN log' = [log EXCEPT ![n] = IF IsPrefix(sent, @) THEN @ ELSE sent]
  /\ haves' = {h \in haves : ~(h.from = n /\ h.life = life[n] /\ h.to = l /\ h.term = term[l] /\ h.len <= len)}
              \cup (IF \E h \in haves : h.from = n /\ h.life = life[n] /\ h.to = l /\ h.term = term[l] /\ h.len > len THEN {}
                    ELSE {[from |-> n, life |-> life[n], to |-> l, term |-> term[l], len |-> len]})
  /\ asked' = [asked EXCEPT ![l].by = IF asked[l].on THEN @ \cup {[from |-> n, life |-> life[n]]} ELSE @]
  /\ UNCHANGED <<floor, life, met, answers, lost, voices, decided>>

IsHeld(n, len) == Cardinality({h.from : h \in {h \in haves : h.to = n /\ h.term = term[n] /\ h.len >= len /\ Listens(n, h)}} \cup {n}) >= Quorum

(* Writes that get their ok. If two leaders decide differently, it stops here. *)
Ok(n, len) ==
  /\ role[n] = "leader" /\ len \in 1..Len(log[n]) /\ IsHeld(n, len)
  /\ log[n][len] = term[n] \/ Mistake = "old terms count"
  /\ LET new == SubSeq(log[n], 1, len) IN
     /\ ~IsPrefix(new, decided)
     /\ Assert(IsPrefix(decided, new), "there are two orders")
     /\ decided' = new
  /\ UNCHANGED <<term, voted, log, role, floor, life, met, answers, lost, voices, haves, asked>>

(* --- a get ------------------------------------------------------------------------------------------------------- *)

(* Its answer has to show at least what had its ok when it came. *)
Get(n) ==
  /\ role[n] = "leader" /\ ~asked[n].on
  /\ asked' = [asked EXCEPT ![n] = [on |-> TRUE, at |-> Len(log[n]), least |-> Len(decided), by |-> {}]]
  /\ UNCHANGED <<term, voted, log, role, floor, life, met, answers, lost, voices, haves, decided>>

(* It is answered from what is there after the last write that the leader had when it came, once that is decided, and only
   after more than half have said since then that they know no newer term. *)
Value(n) ==
  /\ role[n] = "leader" /\ asked[n].on /\ IsHeld(n, asked[n].at)
  /\ Cardinality({a.from : a \in {a \in asked[n].by : Listens(n, a)}} \cup {n}) >= Quorum \/ Mistake = "read alone"
  /\ Assert(asked[n].at >= asked[n].least, "a get shows something old")
  /\ asked' = [asked EXCEPT ![n] = NoGet]
  /\ UNCHANGED <<term, voted, log, role, floor, life, met, answers, lost, voices, haves, decided>>

(* --- a folder is lost. A node that only ends and comes back is one that does nothing for a while ------------------- *)

Lose(n) ==
  /\ lost < MaxLost /\ \A m \in Nodes : role[m] # "empty"
  /\ lost' = lost + 1
  /\ life' = [life EXCEPT ![n] = @ + 1]
  /\ role' = [role EXCEPT ![n] = "empty"]
  /\ term' = [term EXCEPT ![n] = 0]
  /\ voted' = [voted EXCEPT ![n] = Nobody]
  /\ log' = [log EXCEPT ![n] = <<>>]
  /\ floor' = [floor EXCEPT ![n] = <<0, 0>>]
  /\ asked' = [asked EXCEPT ![n] = NoGet]
  /\ UNCHANGED <<met, answers, voices, haves, decided>>

(* m answers the node with the new folder, and listens to its new life from then on. *)
Meet(n, m) ==
  /\ role[n] = "empty" /\ m # n /\ \A a \in answers[n] : a.from # m
  /\ answers' = [answers EXCEPT ![n] = @ \cup {[from |-> m, term |-> term[m], end |-> Promised(m)]}]
  /\ met' = [met EXCEPT ![m][n] = life[n]]
  /\ UNCHANGED <<term, voted, log, role, floor, life, lost, voices, haves, decided, asked>>

Join(n) ==
  /\ role[n] = "empty" /\ Cardinality(answers[n]) = Cardinality(Nodes) - 1
  /\ LET last == CHOOSE a \in answers[n] : \A b \in answers[n] : ~Behind(a.end, b.end)
         high == CHOOSE a \in answers[n] : \A b \in answers[n] : a.term >= b.term
     IN /\ term' = [term EXCEPT ![n] = high.term]
        /\ voted' = [voted EXCEPT ![n] = IF Mistake = "votes again" THEN Nobody ELSE n]
        /\ floor' = [floor EXCEPT ![n] = IF Mistake = "no floor" THEN <<0, 0>> ELSE last.end]
  /\ role' = [role EXCEPT ![n] = "follower"]
  /\ answers' = [answers EXCEPT ![n] = {}]
  /\ UNCHANGED <<log, life, met, lost, voices, haves, decided, asked>>

Next ==
  \/ \E n \in Nodes : Stand(n) \/ Lead(n) \/ Write(n) \/ Get(n) \/ Value(n) \/ Lose(n) \/ Join(n)
  \/ \E n, m \in Nodes : Vote(n, m) \/ Meet(n, m)
  \/ \E n, l \in Nodes, len \in 0..MaxLog : len <= Len(log[l]) /\ Take(n, l, len)
  \/ \E n \in Nodes, len \in 1..MaxLog : Ok(n, len)

Spec == Init /\ [][Next]_vars

(* --- what must always hold, beside the two Asserts above ------------------------------------------------------------ *)

(* Whoever leads in the newest term has everything that got its ok. *)
\* rule: N1 v1, N7 v1
NothingIsLost ==
  \A n \in Nodes : role[n] = "leader" /\ (\A m \in Nodes : term[m] <= term[n]) => IsPrefix(decided, log[n])

(* Two leaders of one term could answer differently. *)
\* rule: N2 v1
OneLeader == \A n, m \in Nodes : role[n] = "leader" /\ role[m] = "leader" /\ term[n] = term[m] => n = m

Same == Permutations(Nodes)
=====================================================================================================================
