-------------------------------- MODULE Ends --------------------------------
(* A key has a value that ends by itself, and the clocks of the nodes differ. It is the plan for `ttl` in
   crates/minikv/src/nodes/. Here a clock can say anything at any time, also after it was set back.

   It is the model of a swap with other words. There a swap made the key taken, and only one could. Here the one that leads
   writes down that the value has ended, if its clock says so and its log doesn't say it yet: that is the action Swap of
   Swap.tla. Whoever asks gets the answer that the log gives at that place, "none" if the end is in it and else the value, and it
   waits like every answer until the log up to there is decided and more than half know nobody else who leads.
   So once somebody was told "none", nobody who asks later sees the value. *)
EXTENDS Swap

VARIABLES gone,    \* somebody was told "none"
          before   \* for each node: whether that was so when the question came that waits there
all == <<term, voted, log, role, voices, haves, shown, asked, gone, before>>

InitEnds == Init /\ gone = FALSE /\ before = [n \in Nodes |-> FALSE]

Ask(n) ==
  /\ role[n] = "leader" /\ ~asked[n].on
  /\ asked' = [asked EXCEPT ![n] = [on |-> TRUE, at |-> Len(log[n]), least |-> Len(shown), by |-> {}]]
  /\ before' = [before EXCEPT ![n] = gone]
  /\ UNCHANGED <<term, voted, log, role, voices, haves, shown, gone>>

Answer(n) ==
  /\ No(n)
  /\ LET has_ended == Swaps(SubSeq(log[n], 1, asked[n].at)) # {} IN
     \/ /\ has_ended \/ Mistake = "by the clock alone"
        /\ gone' = TRUE
     \/ /\ ~has_ended
        /\ Assert(~before[n], "a value is there again that had ended")
        /\ UNCHANGED gone
  /\ UNCHANGED before

NextEnds ==
  \/ \E n \in Nodes : Ask(n) \/ Answer(n)
  \/ /\ UNCHANGED <<gone, before>>
     /\ \/ \E n \in Nodes : Stand(n) \/ Lead(n) \/ Swap(n)
        \/ \E n, m \in Nodes : Vote(n, m)
        \/ \E n, l \in Nodes, len \in 0..MaxLog : len <= Len(log[l]) /\ Take(n, l, len)

SpecEnds == InitEnds /\ [][NextEnds]_all

(* Whoever was told "none" can rely on it: the end is in what everybody has to know. *)
\* rule: N14 v1
TheEndIsKnown == gone => Swaps(shown) # {}
=====================================================================================================================
