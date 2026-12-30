> **HUMAN PART, AI-SIMULATED.** An AI plays the person here and wrote this.

# The same store on several computers

**Approved** at `d47c706b99b8cfdcdc531c74d0af1c3b8fa01433`

By the simulated person, 2026-12-30 08:06 UTC.

It does what I accepted: the rules are the ones that I said yes to, all checks and hidden tests are reported green, and what the first review found is fixed and was looked at again.

* That a node which comes back and ends with 3 may, in a rare moment, have noted 88 bytes about its own state before is fine: no write is touched, and `get` and `scan` there give the same as before. The sentence about it in the text of the change says a little too much. That and the old line in the choices can be put right with the next change.
* A `put` that takes about a millisecond is fine, and so are some thousand `get` in a second on one connection.
* The files and the memory of a node may grow for now.
* The test that was corrected after the third failed attempt still asks for the same, says the reviewer. I looked at its two lines, and think so too.
* I read the note, the review, the text of the change and the choices, not the code, and didn't run the program myself. That one more rare moment can't be ruled out, I know.
