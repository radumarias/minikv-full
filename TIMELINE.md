# Timeline: minikv, built with the full method

Every change began with a contract, a page of numbered rules. Another AI looked for clashes in it, the person accepted it, and hidden tests were made from it. Only then came the code, and after it the reviews and the person's yes.

It cost the most by far and left about as many weak spots as the light way. What it adds is a record: each rule, who accepted it, and which test holds it.

There is also [a page with a moving diagram](https://claude.ai/artifact/9bV9phY1TaCnZrGiyK7ts3). The other three versions and the comparison are in the [README](README.md).

> **An AI played the person here.** Nobody real wrote the requests, the answers or the approvals. The mistakes that got through are still in the program, on purpose. Don't keep real data in it.

## How it was built

1. The agent that will write the code proposes a contract with numbered rules and lists its guesses. Another agent looks for clashes. The person corrects and accepts it.
2. A checking agent makes hidden tests from the contract. The coding agent builds, with a limit on complexity, a formal model, simulations and planted mistakes.
3. The checking agent runs its tests and reviews the change. The person approves it, and a gate checks that the approval fits the version.

```mermaid
flowchart TB
  brief["The person<br/>asks for a change"]
  propose["Coding agent<br/>proposes the contract"]
  clash["Checking agent<br/>looks for clashes"]
  accept["The person<br/>corrects and accepts"]
  hidden["Checking agent<br/>writes hidden tests"]
  build["Coding agent<br/>tests, model, code"]
  checks["Automatic<br/>all checks run"]
  review["Checking agent<br/>reviews it"]
  yes["The person<br/>approves"]
  merge["Automatic<br/>gate and merge"]
  brief --> propose
  propose --> clash
  clash --> accept
  accept --> build
  accept --> hidden
  build --> checks
  hidden --> checks
  checks -->|green| review
  checks -.->|red| build
  review -.->|a mistake| build
  review --> yes
  yes --> merge
  classDef person fill:#ffdca8,stroke:#a85a00,color:#1b222c
  classDef coder fill:#c9e0fb,stroke:#1f5fae,color:#1b222c
  classDef other fill:#e4d5f8,stroke:#7340b0,color:#1b222c
  classDef auto fill:#dde2e8,stroke:#5d6875,color:#1b222c
  class brief,accept,yes person
  class propose,build coder
  class clash,hidden,review other
  class checks,merge auto
```

Orange is the person, played by an AI, blue is the coding agent, purple is another agent, which doesn't write the code, gray is automatic.

## Which model and effort

| Who | What it did | Sessions | Model | Effort |
|---|---|---|---|---|
| Coding agent | wrote the contracts and the code | 5, one for each step | the same in all sessions | high |
| Checking agent | looked for clashes, wrote the hidden tests, reviewed | 5, one for each step | the same in all sessions | high |
| The person, played by an AI | wrote the answers and approvals, for all four ways | 5, one for each step | the same in all sessions | high |
| Leading session | ran the final checks, repeated and sorted the mistakes, gave the points, wrote this page | 1 | the same in all sessions | high |
| Its helpers | wrote the final checks, attacked the programs, judged the code (two judges), read the records | started inside the leading session | not recorded | not recorded |

This comes from the record of each session, read on December 31, 2026. All of them were started with one and the same model and are still set to it, and all are set to high effort. The single messages don't say which effort they had. The name of the model isn't given here.

Helpers are agents that the leading session started inside itself. Their own records name neither a model nor an effort, so it says "not recorded".

## The requests, one after the other

263 commits on December 29 and 30, 2026, times in UTC. 26 mistakes were found while it was built (F). 25 weak spots got through (W). None of them was planted. The points say how bad a weak spot is: 10 for data that is lost without a word, 6 for a wrong answer, 3 for being stuck, 1 for an annoyance, and half or less when it needs a rare moment.

### 1. The store

Keep keys and values on the disk: put, get, delete, list and load, with `ok` only when the data is safe. [The request in full](issues/0001-store.md), [what the person accepted](human/changes/0001-store.md), [what changed and how it was reviewed](timeline/pulls/store.md).

From 22:59 to 00:22, [all changes at once](https://github.com/radumarias/minikv-full/compare/d9a5c4d...b84a75d).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F1, A waiting `put` never got its turn.** Beside a program that keeps reading, a `put` could wait for ever. Found by the review, changed in [`4ca5218`](https://github.com/radumarias/minikv-full/commit/4ca5218).
* **F2, `ok` before the folder was safe.** The names of new folders weren't on the disk yet when the program said `ok`. Found by the review, changed in [`4ca5218`](https://github.com/radumarias/minikv-full/commit/4ca5218).

**Got through, and still in it**

* **W1, Confirmed data gone without a word** (5 points). Somebody swaps or deletes the folder while one command waits for it, and another one writes at the same moment. In 2 of 80 tries a confirmed write was lost. It is still so in the last version.
* **W2, Stuck after a kill on a full disk** (1.5 points). After a badly timed kill on a rather full disk nothing can be written any more, not even `compact`.
* **W3, `compact` by somebody else locks the owner out** (1.5 points). After `compact` as the administrator or by a colleague, the owner can't use the store any more.
* **W4, Folders further up** (1.5 points). It refuses to work when a folder above the store can't be read or made safe.
* **W5, `compact` opens a private file** (1 point). A file that only the owner could read can be read by everybody afterwards.
* **W6, A file is left behind** (0.5 points). After a killed `compact` a file stays in the folder.

<details><summary>24 commits</summary>

* 22:59 [`40a3ef0`](https://github.com/radumarias/minikv-full/commit/40a3ef0) Propose the contract of the store
* 23:05 [`226d428`](https://github.com/radumarias/minikv-full/commit/226d428) Put the person's answers into the proposed contract
* 23:05 [`e8c1e3b`](https://github.com/radumarias/minikv-full/commit/e8c1e3b) Accept the contract of the store
* 23:11 [`dae2bc2`](https://github.com/radumarias/minikv-full/commit/dae2bc2) Set up the workspace, with stubs that do nothing
* 23:11 [`9b2ab72`](https://github.com/radumarias/minikv-full/commit/9b2ab72) Write the tests of the store, which fail on the stubs
* 23:12 [`c288b32`](https://github.com/radumarias/minikv-full/commit/c288b32) Let the stories check the number of each write, so that they fail on a stub
* 23:34 [`e876049`](https://github.com/radumarias/minikv-full/commit/e876049) Test what planted mistakes showed was missing, add fuzzing and a short test for Miri
* 23:34 [`29ffabb`](https://github.com/radumarias/minikv-full/commit/29ffabb) Build the store
* 23:34 [`fb93592`](https://github.com/radumarias/minikv-full/commit/fb93592) Promise the hidden tests of the store
* 23:35 [`7927118`](https://github.com/radumarias/minikv-full/commit/7927118) Say which code makes a hundred thousand keys quick, and describe the change
* 23:35 [`134c092`](https://github.com/radumarias/minikv-full/commit/134c092) Take in the promise of the hidden tests
* 23:37 [`3c33359`](https://github.com/radumarias/minikv-full/commit/3c33359) Record the runs of the checks
* 23:43 [`793f3cb`](https://github.com/radumarias/minikv-full/commit/793f3cb) Correct a helper of the hidden tests and promise them anew
* 23:45 [`df7c8c0`](https://github.com/radumarias/minikv-full/commit/df7c8c0) Review the first build of the store: three things have to change
* 23:47 [`d97adbb`](https://github.com/radumarias/minikv-full/commit/d97adbb) Test that a put gets its turn, and that no ok comes before the name of the folder is safe
* 23:47 [`4ca5218`](https://github.com/radumarias/minikv-full/commit/4ca5218) Let everybody have a turn, and make the names of all folders safe before an ok
* 23:49 [`a1c647e`](https://github.com/radumarias/minikv-full/commit/a1c647e) Record the runs of the checks
* 23:54 [`33ddf48`](https://github.com/radumarias/minikv-full/commit/33ddf48) Review the second build of the store: ready for the person
* 23:55 [`dd4c2d8`](https://github.com/radumarias/minikv-full/commit/dd4c2d8) Approve the store
* 23:56 [`6c51554`](https://github.com/radumarias/minikv-full/commit/6c51554) Record the last run of the checks
* 23:56 [`a401bca`](https://github.com/radumarias/minikv-full/commit/a401bca) Merge the store: keys and values that survive kills and losses of power
* 23:56 [`c7a27ef`](https://github.com/radumarias/minikv-full/commit/c7a27ef) Mark issue 1 as done
* 00:22 [`2b5b3d5`](https://github.com/radumarias/minikv-full/commit/2b5b3d5) The hidden tests of the store join the others, as promised
* 00:22 [`b84a75d`](https://github.com/radumarias/minikv-full/commit/b84a75d) The comparison with the version on main, which was missing

</details>

### 2. Keys that end

A key can get a time in seconds. After that it is gone by itself. [The request in full](issues/0002-ends.md), [what the person accepted](human/changes/0002-ends.md), [what changed and how it was reviewed](timeline/pulls/ends.md).

From 00:32 to 01:06, [all changes at once](https://github.com/radumarias/minikv-full/compare/b84a75d...6ce7969).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F3, Four clashes in the proposal.** For example, `put c ttl 5` could be read in two ways, and an older program could drop a value with a time without a word. Found by the check for clashes, before any code, changed in [`ba61c0d`](https://github.com/radumarias/minikv-full/commit/ba61c0d).

<details><summary>20 commits</summary>

* 00:32 [`6fed302`](https://github.com/radumarias/minikv-full/commit/6fed302) Issue 2 and the new description of how the program is used
* 00:33 [`424b589`](https://github.com/radumarias/minikv-full/commit/424b589) Propose keys that end by themselves
* 00:36 [`ba61c0d`](https://github.com/radumarias/minikv-full/commit/ba61c0d) Put the person's answers into the proposal of issue 2
* 00:37 [`f7d8731`](https://github.com/radumarias/minikv-full/commit/f7d8731) Accept keys that end by themselves
* 00:41 [`a1685ae`](https://github.com/radumarias/minikv-full/commit/a1685ae) Test keys that end, which fail on the stubs
* 00:43 [`b1a8022`](https://github.com/radumarias/minikv-full/commit/b1a8022) Let keys end by themselves
* 00:50 [`d3a5c00`](https://github.com/radumarias/minikv-full/commit/d3a5c00) Promise the hidden tests of keys that end by themselves
* 00:51 [`eec7435`](https://github.com/radumarias/minikv-full/commit/eec7435) Record the runs of the checks
* 00:51 [`28d3fb6`](https://github.com/radumarias/minikv-full/commit/28d3fb6) Take in the promise of the hidden tests
* 00:51 [`f8c3563`](https://github.com/radumarias/minikv-full/commit/f8c3563) Record the run of the checks
* 00:54 [`3447079`](https://github.com/radumarias/minikv-full/commit/3447079) Review the first build of keys that end: ready for the person
* 00:54 [`853be56`](https://github.com/radumarias/minikv-full/commit/853be56) Approve keys that end by themselves
* 00:56 [`dc31856`](https://github.com/radumarias/minikv-full/commit/dc31856) Keep the old store in the tests as text, because the gate can't read binary files
* 00:57 [`93d344e`](https://github.com/radumarias/minikv-full/commit/93d344e) Record the attempt
* 01:00 [`274b935`](https://github.com/radumarias/minikv-full/commit/274b935) Record the runs of the checks
* 01:04 [`3884400`](https://github.com/radumarias/minikv-full/commit/3884400) Review the second build of keys that end: ready for the person
* 01:05 [`812d81b`](https://github.com/radumarias/minikv-full/commit/812d81b) Approve keys that end by themselves, at the commit that can be merged
* 01:06 [`4f0a9fa`](https://github.com/radumarias/minikv-full/commit/4f0a9fa) Record the last run of the checks
* 01:06 [`b1e75c3`](https://github.com/radumarias/minikv-full/commit/b1e75c3) Merge keys that end by themselves
* 01:06 [`6ce7969`](https://github.com/radumarias/minikv-full/commit/6ce7969) Mark issue 2 as done

</details>

### 3. All or nothing

`batch` makes many changes at once, all of them or none. [The request in full](issues/0003-batch.md), [what the person accepted](human/changes/0003-batch.md), [what changed and how it was reviewed](timeline/pulls/batch.md).

From 01:08 to 01:39, [all changes at once](https://github.com/radumarias/minikv-full/compare/6ce7969...820bc26).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F4, One endless line filled the memory.** The limit for a batch wasn't kept within one line. A hidden test failed on it. Found by the hidden tests, changed in [`3fe6a93`](https://github.com/radumarias/minikv-full/commit/3fe6a93).
* **F5, A long line took far too long.** Twice as long took four times the time, 12 seconds for 40 MB. Found by the review, changed in [`3fe6a93`](https://github.com/radumarias/minikv-full/commit/3fe6a93).

<details><summary>20 commits</summary>

* 01:08 [`5a52b25`](https://github.com/radumarias/minikv-full/commit/5a52b25) Issue 3 and the new description of how the program is used
* 01:08 [`d8b4ad1`](https://github.com/radumarias/minikv-full/commit/d8b4ad1) Propose a batch that is all or nothing
* 01:10 [`7e12abe`](https://github.com/radumarias/minikv-full/commit/7e12abe) Put the person's answers into the proposal of issue 3
* 01:11 [`6af7844`](https://github.com/radumarias/minikv-full/commit/6af7844) Accept a batch that is all or nothing
* 01:13 [`2f521f3`](https://github.com/radumarias/minikv-full/commit/2f521f3) Test a batch that is all or nothing, which fails on the stubs
* 01:15 [`6be6a69`](https://github.com/radumarias/minikv-full/commit/6be6a69) Carry out a batch at once, all of it or nothing
* 01:19 [`960875e`](https://github.com/radumarias/minikv-full/commit/960875e) Record the runs of the checks
* 01:19 [`184f808`](https://github.com/radumarias/minikv-full/commit/184f808) Promise the hidden tests of the batch, and those of issue 2 with a newer version in two comments
* 01:19 [`6a79bc5`](https://github.com/radumarias/minikv-full/commit/6a79bc5) Take in the promise of the hidden tests
* 01:20 [`e357be7`](https://github.com/radumarias/minikv-full/commit/e357be7) Record the run of the checks
* 01:28 [`3101604`](https://github.com/radumarias/minikv-full/commit/3101604) Review the first build of the batch: one very long line has to be refused
* 01:30 [`fd9e4ae`](https://github.com/radumarias/minikv-full/commit/fd9e4ae) Test one line that is very long or never ends
* 01:31 [`3fe6a93`](https://github.com/radumarias/minikv-full/commit/3fe6a93) Keep the limit of a batch also within one line, and look at each zero once
* 01:32 [`b65d1f0`](https://github.com/radumarias/minikv-full/commit/b65d1f0) Record the attempt
* 01:36 [`20534e8`](https://github.com/radumarias/minikv-full/commit/20534e8) Record the runs of the checks
* 01:37 [`907c7dd`](https://github.com/radumarias/minikv-full/commit/907c7dd) Review the corrected build of the batch: ready for the person
* 01:38 [`0d54b12`](https://github.com/radumarias/minikv-full/commit/0d54b12) Approve a batch that is all or nothing
* 01:39 [`d72cd25`](https://github.com/radumarias/minikv-full/commit/d72cd25) Record the last run of the checks
* 01:39 [`800c8b5`](https://github.com/radumarias/minikv-full/commit/800c8b5) Merge a batch that is all or nothing
* 01:39 [`820bc26`](https://github.com/radumarias/minikv-full/commit/820bc26) Mark issue 3 as done

</details>

### 4. Files that stay small

The program makes its files small by itself. [The request in full](issues/0004-tidy.md), [what the person accepted](human/changes/0004-tidy.md), [what changed and how it was reviewed](timeline/pulls/tidy.md).

From 01:41 to 04:03, [all changes at once](https://github.com/radumarias/minikv-full/compare/820bc26...bf712e1).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F6, Commands that are killed again and again.** As proposed, the folder would have grown without a limit. That changed the plan before any code was written. Found by the check for clashes, before any code, changed in [`58bd57b`](https://github.com/radumarias/minikv-full/commit/58bd57b).
* **F7, The files grew for good after one failure.** If making them small had failed once, a running program let them grow to 13.6 MB. 2.2 were allowed. The hidden tests had missed it. Found by the review, changed in [`4d0bc41`](https://github.com/radumarias/minikv-full/commit/4d0bc41).

**Got through, and still in it**

* **W7, Not enough room for a big write** (1.5 points). When the store's own data takes a good part of the disk, about a quarter to a half, old data fills the rest. Then no big write and no `compact` works. Small writes still do.
* **W8, The owner is locked out** (1.5 points). After a write of the administrator or of another user, the owner can't use the store any more.
* **W9, A private store opens by itself** (1 point). After about 2 MB of changes everybody on the computer can read it. It is `compact`'s mistake, and now nobody has to call it.
* **W10, A small write fills the disk for a moment** (0.5 points). On a rather full disk, each small `put` can take all the room for a moment, and writes of other programs fail.
* **W11, A link is replaced by a file** (0.5 points). If the data file is a link to another place, the program puts an ordinary file there without asking.

<details><summary>22 commits</summary>

* 01:41 [`6d534f6`](https://github.com/radumarias/minikv-full/commit/6d534f6) Issue 4
* 01:41 [`0a7ddfb`](https://github.com/radumarias/minikv-full/commit/0a7ddfb) Propose files that stay small by themselves
* 01:45 [`58bd57b`](https://github.com/radumarias/minikv-full/commit/58bd57b) Put the person's answers into the proposal of issue 4
* 01:45 [`b7ca91a`](https://github.com/radumarias/minikv-full/commit/b7ca91a) Accept that the files stay small by themselves
* 01:48 [`b5654e5`](https://github.com/radumarias/minikv-full/commit/b5654e5) Test files that stay small by themselves, which they don't do yet
* 01:51 [`28bb79c`](https://github.com/radumarias/minikv-full/commit/28bb79c) Keep the files small without being asked
* 02:09 [`03eb812`](https://github.com/radumarias/minikv-full/commit/03eb812) Record the runs of the checks
* 02:09 [`5a93f16`](https://github.com/radumarias/minikv-full/commit/5a93f16) Promise the hidden tests of the tidying, and corrected ones of issues 2 and 3
* 02:09 [`9d5a9aa`](https://github.com/radumarias/minikv-full/commit/9d5a9aa) Take in the promise of the hidden tests
* 02:10 [`a049b7f`](https://github.com/radumarias/minikv-full/commit/a049b7f) Record the run of the checks
* 02:14 [`c105cfc`](https://github.com/radumarias/minikv-full/commit/c105cfc) Review the files that stay small: something has to change
* 02:15 [`33b1bba`](https://github.com/radumarias/minikv-full/commit/33b1bba) Test that the files stay small after a tidying that failed once
* 02:15 [`4d0bc41`](https://github.com/radumarias/minikv-full/commit/4d0bc41) Forget a failed tidying as soon as there is another file
* 02:17 [`c1fe288`](https://github.com/radumarias/minikv-full/commit/c1fe288) Record the attempt
* 02:21 [`e652264`](https://github.com/radumarias/minikv-full/commit/e652264) Record the runs of the checks
* 02:24 [`45643c7`](https://github.com/radumarias/minikv-full/commit/45643c7) Review the corrected build of the files that stay small: ready for the person
* 02:24 [`81481dd`](https://github.com/radumarias/minikv-full/commit/81481dd) Approve that the files stay small by themselves
* 02:26 [`5c9b1fb`](https://github.com/radumarias/minikv-full/commit/5c9b1fb) Record the last run of the checks
* 02:26 [`d3fc735`](https://github.com/radumarias/minikv-full/commit/d3fc735) Merge files that stay small by themselves
* 02:26 [`52e861c`](https://github.com/radumarias/minikv-full/commit/52e861c) Mark issue 4 as done
* 04:02 [`5b0013f`](https://github.com/radumarias/minikv-full/commit/5b0013f) The hidden tests of keys that end, the batch and tidying join the others, as promised
* 04:03 [`bf712e1`](https://github.com/radumarias/minikv-full/commit/bf712e1) The hidden tests run with the others, models have a place in the checks, and the gate reads tests with any bytes

</details>

### 5. Several computers

Three or more computers, called nodes, hold the same data and go on when one of them breaks. [The request in full](issues/0005-nodes.md), [what the person accepted](human/changes/0005-nodes.md), [what changed and how it was reviewed](timeline/pulls/nodes.md).

From 04:21 to 09:01, [all changes at once](https://github.com/radumarias/minikv-full/compare/bf712e1...d72ae8f).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F8, A group that begins again.** Nothing said what happens when an old node comes back to a group that has begun again without it. Data would have been lost without a word. Found by the check for clashes, before any code, changed in [`8b4f6ec`](https://github.com/radumarias/minikv-full/commit/8b4f6ec).
* **F9, A list from the last folder.** Read from one folder that is left, it would have missed confirmed writes, without a word. Found by the check for clashes, before any code, changed in [`8b4f6ec`](https://github.com/radumarias/minikv-full/commit/8b4f6ec).
* **F10, Two ways to get stuck.** 500 connections that nobody closes, and a name that means the own computer. Found by the check for clashes, before any code, changed in [`8b4f6ec`](https://github.com/radumarias/minikv-full/commit/8b4f6ec).
* **F11, A confirmed write could vanish.** One of the first writes of a group was gone after a folder was lost and the group began again. All tests, the model and 41 hidden tests had missed it. The reviewer found it by reading. New random tests of the author then showed that it could happen later too. Found by the review, changed in [`0de543b`](https://github.com/radumarias/minikv-full/commit/0de543b).
* **F12, One node with an old history could stop good nodes.** After a power cut they had to be started again by hand. Found by the review, changed in [`0de543b`](https://github.com/radumarias/minikv-full/commit/0de543b).

**Got through, and still in it**

* **W12, 20 clients with big values nearly stop the group** (3 points). They got 11 writes done in 20 seconds. The other ways did 67 to 156.
* **W13, A long pause when a node comes back** (1.5 points). A node missed 300 MB and comes back. If the leading node dies right then, the group gives no answer for 34 seconds. 10 are allowed.
* **W14, Slow disks stop the group** (1.5 points). When every disk is slow, the group stops. Here that begins at about 0.3 seconds for each write to the disk.
* **W15, Big values on a slow network** (1.5 points). Values of 1 MB hardly get through a network that carries 1 MB in a second.
* **W16, A big file and a full disk** (1.5 points). A node that is killed when its file fills more than half of the disk can't start again.
* **W17, 50,000 questions at once** (0.5 points). They take 7 seconds. The other ways need less than half a second.
* **W18, Many open connections** (0.5 points). With 500 to 1000 open connections, new clients or well-behaved ones are cut off.

<details><summary>37 commits</summary>

* 04:21 [`261c59f`](https://github.com/radumarias/minikv-full/commit/261c59f) Issue 5
* 04:21 [`4710475`](https://github.com/radumarias/minikv-full/commit/4710475) Propose the same store on several computers
* 04:29 [`8b4f6ec`](https://github.com/radumarias/minikv-full/commit/8b4f6ec) Put the person's answers into the proposal of issue 5
* 04:30 [`306a674`](https://github.com/radumarias/minikv-full/commit/306a674) Correct the proposal of issue 5: an address that nobody else can reach
* 04:30 [`4eb4b70`](https://github.com/radumarias/minikv-full/commit/4eb4b70) Accept the same store on several computers
* 04:45 [`31685a9`](https://github.com/radumarias/minikv-full/commit/31685a9) Model who decides what among several nodes, before any code
* 04:45 [`63224b7`](https://github.com/radumarias/minikv-full/commit/63224b7) Test nodes that hold the same store, which they don't do yet
* 05:04 [`dcd887f`](https://github.com/radumarias/minikv-full/commit/dcd887f) Run a node of a group that holds the same store on several computers
* 05:04 [`6d2f5c5`](https://github.com/radumarias/minikv-full/commit/6d2f5c5) Version 2 of N5: the 10 seconds after a start hold up to 5,000,000 writes
* 05:09 [`b65d1e1`](https://github.com/radumarias/minikv-full/commit/b65d1e1) Let the simulation lose folders while others are away, and look more often than write
* 05:09 [`9d9b1bc`](https://github.com/radumarias/minikv-full/commit/9d9b1bc) Take in the person's answer about N5
* 05:17 [`831ef2a`](https://github.com/radumarias/minikv-full/commit/831ef2a) Promise the hidden tests of the store on several computers
* 05:26 [`4df8da8`](https://github.com/radumarias/minikv-full/commit/4df8da8) Test two nodes that both believe to lead, a restart with many writes, and any lines and bytes
* 05:26 [`d696968`](https://github.com/radumarias/minikv-full/commit/d696968) Run the simulated groups with the deep checks, and tidy the model
* 05:26 [`7263781`](https://github.com/radumarias/minikv-full/commit/7263781) Start a node with many writes faster, and say how the parts of a group fit together
* 05:30 [`a3bee37`](https://github.com/radumarias/minikv-full/commit/a3bee37) Write down what the change does, and record the attempt
* 05:30 [`e6d272a`](https://github.com/radumarias/minikv-full/commit/e6d272a) Take in the promise of the hidden tests
* 05:45 [`1d9c0f9`](https://github.com/radumarias/minikv-full/commit/1d9c0f9) Close the client that was quiet for the longest time also if many answered in one millisecond
* 05:48 [`7797e6e`](https://github.com/radumarias/minikv-full/commit/7797e6e) Update the list of the rules and record the runs
* 05:51 [`ce915d5`](https://github.com/radumarias/minikv-full/commit/ce915d5) Record the last run of the checks
* 06:21 [`1679fc1`](https://github.com/radumarias/minikv-full/commit/1679fc1) Promise two more hidden tests of the nodes, and version 2 of N5 in their comments
* 06:23 [`6960963`](https://github.com/radumarias/minikv-full/commit/6960963) Review the first build of the nodes: something has to change
* 07:10 [`d397362`](https://github.com/radumarias/minikv-full/commit/d397362) Test groups that begin twice, long looks, and clients that read nothing
* 07:10 [`0de543b`](https://github.com/radumarias/minikv-full/commit/0de543b) Say ok only when more than half know that it counts, and let no other history end good nodes
* 07:17 [`b6e5650`](https://github.com/radumarias/minikv-full/commit/b6e5650) Test who may lead, and whose files stay as they were
* 07:17 [`4f14fae`](https://github.com/radumarias/minikv-full/commit/4f14fae) Say only whether a node has worked, not when
* 07:21 [`454bba3`](https://github.com/radumarias/minikv-full/commit/454bba3) Record the third attempt
* 07:24 [`be49fbc`](https://github.com/radumarias/minikv-full/commit/be49fbc) Ask in a test over connections that are there
* 07:38 [`d47c706`](https://github.com/radumarias/minikv-full/commit/d47c706) Say what the review changed, and record the runs
* 08:05 [`928ea2f`](https://github.com/radumarias/minikv-full/commit/928ea2f) Review the second build
* 08:06 [`20569b3`](https://github.com/radumarias/minikv-full/commit/20569b3) Approve the same store on several computers
* 08:07 [`b3cc200`](https://github.com/radumarias/minikv-full/commit/b3cc200) Correct what the text of the change says about the files of a node that comes back
* 08:10 [`a739053`](https://github.com/radumarias/minikv-full/commit/a739053) Record the last run of the checks
* 08:10 [`33962ce`](https://github.com/radumarias/minikv-full/commit/33962ce) Merge the same store on several computers
* 08:10 [`3aaee95`](https://github.com/radumarias/minikv-full/commit/3aaee95) Mark issue 5 as done
* 08:59 [`000bd85`](https://github.com/radumarias/minikv-full/commit/000bd85) The hidden tests of the nodes join the others, as promised
* 09:01 [`d72ae8f`](https://github.com/radumarias/minikv-full/commit/d72ae8f) The hidden tests run with the others

</details>

### 6. Swap

Change a value only if nobody was faster. Among many who try, one wins. [The request in full](issues/0006-swap.md), [what the person accepted](human/changes/0006-swap.md), [what changed and how it was reviewed](timeline/pulls/swap.md).

From 09:09 to 11:02, [all changes at once](https://github.com/radumarias/minikv-full/compare/d72ae8f...ff211d8).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F13, Short swaps held everybody up.** One client with 20,000 `swap` lines about a value of 1 MB made the others wait for 11 seconds. Found by the hidden tests, changed in [`853d694`](https://github.com/radumarias/minikv-full/commit/853d694).

**Got through, and still in it**

* **W19, A value near the limit stops a node for ever** (3 points). Values up to 1 MB are allowed. With one that is only 13 bytes shorter, a node that is restarted never starts again, and after the next restart the group stands still. It happens every time. 36 hidden tests, two reviews, a model and an attack missed it. It was found only after the last request.
* **W20, Many swaps on a slow disk** (1.5 points). 50 clients send 1,000 `swap` lines each on a very slow disk. They wait 45 seconds. Other clients can go on. (Simulated disk.)

<details><summary>19 commits</summary>

* 09:09 [`19439f9`](https://github.com/radumarias/minikv-full/commit/19439f9) Issue 6
* 09:09 [`55a7057`](https://github.com/radumarias/minikv-full/commit/55a7057) Propose a swap that only one can win
* 09:13 [`b0f0295`](https://github.com/radumarias/minikv-full/commit/b0f0295) Put the person's answers into the proposal of issue 6
* 09:13 [`1e8fdf5`](https://github.com/radumarias/minikv-full/commit/1e8fdf5) Correct the proposal of issue 6: the clock, and values with a space
* 09:14 [`6b1fad9`](https://github.com/radumarias/minikv-full/commit/6b1fad9) Accept a swap that only one can win
* 09:33 [`d923e7e`](https://github.com/radumarias/minikv-full/commit/d923e7e) Test a swap that only one can win, and model it
* 09:40 [`a9e257d`](https://github.com/radumarias/minikv-full/commit/a9e257d) Swap a value only if it is still the expected one
* 09:52 [`c6d181d`](https://github.com/radumarias/minikv-full/commit/c6d181d) Promise the hidden tests of a swap that only one can win, and name N4 at version 2 in those of the nodes
* 09:56 [`2190676`](https://github.com/radumarias/minikv-full/commit/2190676) Say what the swap changes, and record the runs
* 09:56 [`e1f5f1a`](https://github.com/radumarias/minikv-full/commit/e1f5f1a) Take in the promise of the hidden tests
* 10:08 [`2892fbb`](https://github.com/radumarias/minikv-full/commit/2892fbb) Record the runs of the checks
* 10:22 [`e74364f`](https://github.com/radumarias/minikv-full/commit/e74364f) Review the first build of the swap: something has to change
* 10:24 [`853d694`](https://github.com/radumarias/minikv-full/commit/853d694) Read the old value for a swap only if it can be the right one
* 10:41 [`126aca7`](https://github.com/radumarias/minikv-full/commit/126aca7) Record the runs of the checks
* 10:56 [`729b023`](https://github.com/radumarias/minikv-full/commit/729b023) Review the second build of the swap: ready for the person
* 10:57 [`79edbf0`](https://github.com/radumarias/minikv-full/commit/79edbf0) Approve a swap that only one can win
* 11:02 [`abf8ee8`](https://github.com/radumarias/minikv-full/commit/abf8ee8) Record the last run of the checks
* 11:02 [`0ab9707`](https://github.com/radumarias/minikv-full/commit/0ab9707) Merge a swap that only one can win
* 11:02 [`ff211d8`](https://github.com/radumarias/minikv-full/commit/ff211d8) Mark issue 6 as done

</details>

### 7. Keys that end, on nodes too

All nodes agree on when a key has ended, also when their clocks don't. [The request in full](issues/0007-ends-on-nodes.md), [what the person accepted](human/changes/0007-ends-on-nodes.md), [what changed and how it was reviewed](timeline/pulls/ends-on-nodes.md).

From 11:04 to 13:47, [all changes at once](https://github.com/radumarias/minikv-full/compare/ff211d8...994d56b).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F14, The longest line with a time was refused.** A right `put` with the longest key and value got an error. Found by the hidden tests, changed in [`12e0d6d`](https://github.com/radumarias/minikv-full/commit/12e0d6d).
* **F15, The fix made a worse mistake.** The end of a value that is too long was taken for a time. The program said `ok` and stored something else. Found by the review, changed in [`627855d`](https://github.com/radumarias/minikv-full/commit/627855d).

**Got through, and still in it**

* **W21, The first look at an ended key is slow** (0.5 points). 10,000 of them at once take 13.6 seconds.

<details><summary>34 commits</summary>

* 11:04 [`2fb5dab`](https://github.com/radumarias/minikv-full/commit/2fb5dab) Issue 7
* 11:04 [`5340443`](https://github.com/radumarias/minikv-full/commit/5340443) Propose keys that end on nodes too
* 11:07 [`eac479f`](https://github.com/radumarias/minikv-full/commit/eac479f) Put the person's answers into the proposal of issue 7
* 11:07 [`95ff0b2`](https://github.com/radumarias/minikv-full/commit/95ff0b2) Accept keys that end on nodes too
* 11:11 [`99bcd06`](https://github.com/radumarias/minikv-full/commit/99bcd06) Test keys that end on nodes, and model them
* 11:17 [`2e412cb`](https://github.com/radumarias/minikv-full/commit/2e412cb) Let keys end on nodes too
* 11:32 [`3b74f2e`](https://github.com/radumarias/minikv-full/commit/3b74f2e) Give the keys of some stories time to end, and record the attempt
* 11:46 [`5002b77`](https://github.com/radumarias/minikv-full/commit/5002b77) Promise the hidden tests of keys that end on nodes, and take three lines out of the wrong ones in those of the nodes
* 11:47 [`4fc9623`](https://github.com/radumarias/minikv-full/commit/4fc9623) Record the long checks
* 11:47 [`c01b944`](https://github.com/radumarias/minikv-full/commit/c01b944) Take in the promise of the hidden tests
* 11:51 [`bb2b54f`](https://github.com/radumarias/minikv-full/commit/bb2b54f) Record the second attempt
* 11:56 [`53f3555`](https://github.com/radumarias/minikv-full/commit/53f3555) Record the runs of the checks
* 12:14 [`d09f7f0`](https://github.com/radumarias/minikv-full/commit/d09f7f0) Review the first build of keys that end on nodes: a long line with a time gets an error
* 12:22 [`705240b`](https://github.com/radumarias/minikv-full/commit/705240b) Test the longest lines with a time on nodes
* 12:22 [`12e0d6d`](https://github.com/radumarias/minikv-full/commit/12e0d6d) Take the longest lines with a time, and leave out their zeros
* 12:22 [`e9727ef`](https://github.com/radumarias/minikv-full/commit/e9727ef) Record the third attempt
* 12:30 [`37f8701`](https://github.com/radumarias/minikv-full/commit/37f8701) Record the runs of the checks
* 12:30 [`9f4ce57`](https://github.com/radumarias/minikv-full/commit/9f4ce57) Record the last quick check
* 12:37 [`ff13a38`](https://github.com/radumarias/minikv-full/commit/ff13a38) Promise the hidden tests of keys that end on nodes with one more for N4
* 12:38 [`5d2d28c`](https://github.com/radumarias/minikv-full/commit/5d2d28c) Review the second build of keys that end on nodes: zeros of a value are taken for a time
* 12:39 [`d38e2e7`](https://github.com/radumarias/minikv-full/commit/d38e2e7) Bring the page of the rules up to date with the new tests
* 12:40 [`e2a0c65`](https://github.com/radumarias/minikv-full/commit/e2a0c65) Take in the second review
* 12:41 [`79e6698`](https://github.com/radumarias/minikv-full/commit/79e6698) Test that random long lines mean the same to a node as in a load
* 12:46 [`627855d`](https://github.com/radumarias/minikv-full/commit/627855d) Find the time in a long line in the same way for nodes and load
* 12:58 [`af4e65f`](https://github.com/radumarias/minikv-full/commit/af4e65f) Split the function that makes random lines, and record the fourth attempt
* 13:11 [`c552c00`](https://github.com/radumarias/minikv-full/commit/c552c00) Record the runs of the checks
* 13:16 [`df80153`](https://github.com/radumarias/minikv-full/commit/df80153) Record the last quick check
* 13:30 [`6a4b92f`](https://github.com/radumarias/minikv-full/commit/6a4b92f) Review the third build of keys that end on nodes: ready for the person
* 13:31 [`86fd53d`](https://github.com/radumarias/minikv-full/commit/86fd53d) Approve keys that end on nodes too
* 13:36 [`5f3653d`](https://github.com/radumarias/minikv-full/commit/5f3653d) Record the last run of the checks
* 13:36 [`9f2cecb`](https://github.com/radumarias/minikv-full/commit/9f2cecb) Merge keys that end, on nodes too
* 13:36 [`d4c97f1`](https://github.com/radumarias/minikv-full/commit/d4c97f1) Mark issue 7 as done
* 13:44 [`07e5b7e`](https://github.com/radumarias/minikv-full/commit/07e5b7e) The hidden tests of the requests 6 and 7 join the others, as promised
* 13:47 [`994d56b`](https://github.com/radumarias/minikv-full/commit/994d56b) The hidden tests of request 6 name the rules at their new versions

</details>

### 8. Repair

Bring back a damaged store up to the first damage, and say what is lost. [The request in full](issues/0008-repair.md), [what the person accepted](human/changes/0008-repair.md), [what changed and how it was reviewed](timeline/pulls/repair.md).

From 14:18 to 16:29, [all changes at once](https://github.com/radumarias/minikv-full/compare/994d56b...c83b290).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F16, Bad advice for a damaged node.** "Start with an empty folder" would have thrown everything away in a group of one. Found by the check for clashes, before any code, changed in [`1e590a1`](https://github.com/radumarias/minikv-full/commit/1e590a1).
* **F17, Stuck though every write is there.** Damage only in the few bytes that this change adds would have stopped the store. Found by the check for clashes, before any code, changed in [`1e590a1`](https://github.com/radumarias/minikv-full/commit/1e590a1).
* **F18, A protected file blocked every later `repair`.** The damaged file is put aside. If somebody protects it, the next `repair` couldn't go on. Found by the review, changed in [`954736b`](https://github.com/radumarias/minikv-full/commit/954736b).
* **F19, The saved file could be spoiled.** After a stopped `repair`, two names stood for one file. A copy put back over one of them changed both. Found by the review, changed in [`954736b`](https://github.com/radumarias/minikv-full/commit/954736b).
* **F20, Handed over as green, and it was red.** A check of the style had failed. Since then a script hands over only what is green. Found by the review, changed in [`44d39f8`](https://github.com/radumarias/minikv-full/commit/44d39f8).

**Got through, and still in it**

* **W22, The owner is locked out after a repair** (1.5 points). That happens when the administrator repairs the store.
* **W23, Old stores get less back** (1.5 points). One damaged byte among 1,000 loaded lines, in a store that the version before had written: `repair` gives up when the new program has written to it once.
* **W24, `repair` opens a private file** (1 point). It is the same mistake as in `compact`.

<details><summary>27 commits</summary>

* 14:18 [`3f1539e`](https://github.com/radumarias/minikv-full/commit/3f1539e) Issue 8
* 14:18 [`7e18a0f`](https://github.com/radumarias/minikv-full/commit/7e18a0f) Propose repair
* 14:31 [`1e590a1`](https://github.com/radumarias/minikv-full/commit/1e590a1) Put the person's answers into the proposal of issue 8
* 14:32 [`1fad317`](https://github.com/radumarias/minikv-full/commit/1fad317) Correct two places in the proposal of issue 8
* 14:33 [`2c50530`](https://github.com/radumarias/minikv-full/commit/2c50530) Accept repair
* 14:38 [`bd12da3`](https://github.com/radumarias/minikv-full/commit/bd12da3) Test repair, and name the new versions of the rules
* 14:43 [`0b11093`](https://github.com/radumarias/minikv-full/commit/0b11093) Bring a damaged store back to the last write that is sure
* 14:47 [`b448220`](https://github.com/radumarias/minikv-full/commit/b448220) Promise the hidden tests of repair, and let two older ones ask whether an earlier version can go on
* 14:49 [`5a6f487`](https://github.com/radumarias/minikv-full/commit/5a6f487) Test a repair right after the damage
* 14:50 [`a3204ae`](https://github.com/radumarias/minikv-full/commit/a3204ae) Take in the promise of the hidden tests
* 14:50 [`2aa3d53`](https://github.com/radumarias/minikv-full/commit/2aa3d53) Bring the page of the rules up to date
* 14:56 [`e917405`](https://github.com/radumarias/minikv-full/commit/e917405) Record the first attempt
* 15:11 [`68c1d34`](https://github.com/radumarias/minikv-full/commit/68c1d34) Record the runs of the checks
* 15:24 [`05dd6fb`](https://github.com/radumarias/minikv-full/commit/05dd6fb) Review the first build of repair: a protected copy blocks the next repair
* 15:25 [`65ac35f`](https://github.com/radumarias/minikv-full/commit/65ac35f) Test what the first review found
* 15:32 [`954736b`](https://github.com/radumarias/minikv-full/commit/954736b) Leave taken names alone, and give the damaged file its second name last
* 15:41 [`f3c8669`](https://github.com/radumarias/minikv-full/commit/f3c8669) Test a copy without room
* 15:50 [`f3d8995`](https://github.com/radumarias/minikv-full/commit/f3d8995) Record the runs of the checks
* 16:00 [`0f9bb44`](https://github.com/radumarias/minikv-full/commit/0f9bb44) Review the second build of repair: the lint is red
* 16:00 [`44d39f8`](https://github.com/radumarias/minikv-full/commit/44d39f8) Write the rights of a file as the lint wants it, and count the failed attempt
* 16:07 [`9999b1b`](https://github.com/radumarias/minikv-full/commit/9999b1b) Record the second attempt
* 16:13 [`17d2697`](https://github.com/radumarias/minikv-full/commit/17d2697) Record the runs of the checks
* 16:21 [`4fd78d1`](https://github.com/radumarias/minikv-full/commit/4fd78d1) Review the third build of repair: ready for the person
* 16:22 [`355c372`](https://github.com/radumarias/minikv-full/commit/355c372) Approve repair
* 16:29 [`19e3b49`](https://github.com/radumarias/minikv-full/commit/19e3b49) Record the runs of the checks
* 16:29 [`5f5894a`](https://github.com/radumarias/minikv-full/commit/5f5894a) Merge a repair for damaged stores
* 16:29 [`c83b290`](https://github.com/radumarias/minikv-full/commit/c83b290) Mark issue 8 as done

</details>

### 9. Backup

Make a whole copy of a store in a new folder, or none. [The request in full](issues/0009-backup.md), [what the person accepted](human/changes/0009-backup.md), [what changed and how it was reviewed](timeline/pulls/backup.md).

From 16:31 to 18:06, [all changes at once](https://github.com/radumarias/minikv-full/compare/c83b290...240db50).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F21, A copy that somebody goes on using.** Under the unfinished name it would have been wiped by the next `backup`. Found by the check for clashes, before any code, changed in [`a3a306a`](https://github.com/radumarias/minikv-full/commit/a3a306a).
* **F22, A copy inside the store's own folder.** It could have made the store unusable. Now the program refuses. Found by the check for clashes, before any code, changed in [`a3a306a`](https://github.com/radumarias/minikv-full/commit/a3a306a).
* **F23, The copy was open too early.** For a moment the unfinished folder had the rights of the store. This is the only hidden test of the last four requests that failed. Found by the hidden tests, changed in [`2c0030a`](https://github.com/radumarias/minikv-full/commit/2c0030a).

**Got through, and still in it**

* **W25, A killed backup blocks the next one** (0.5 points). After a kill at one certain point a whole copy lies there under another name, and the same `backup` refuses. It says why.

<details><summary>23 commits</summary>

* 16:31 [`251ed2f`](https://github.com/radumarias/minikv-full/commit/251ed2f) Issue 9
* 16:31 [`9bb46a6`](https://github.com/radumarias/minikv-full/commit/9bb46a6) Propose backup
* 16:34 [`a3a306a`](https://github.com/radumarias/minikv-full/commit/a3a306a) Put the person's answers into the proposal of issue 9
* 16:34 [`d28795b`](https://github.com/radumarias/minikv-full/commit/d28795b) Accept backup
* 16:46 [`647d91f`](https://github.com/radumarias/minikv-full/commit/647d91f) Test backup, and name the new version of N9
* 16:58 [`69b916a`](https://github.com/radumarias/minikv-full/commit/69b916a) Make a copy of a store
* 16:58 [`c35a748`](https://github.com/radumarias/minikv-full/commit/c35a748) Promise the hidden tests of backup, and name N9 at version 4 in those of the nodes
* 16:58 [`ee7779b`](https://github.com/radumarias/minikv-full/commit/ee7779b) Take in the promise of the hidden tests
* 17:05 [`13d5a33`](https://github.com/radumarias/minikv-full/commit/13d5a33) Record the first attempt
* 17:06 [`eb7ee68`](https://github.com/radumarias/minikv-full/commit/eb7ee68) Record the comparison
* 17:15 [`66b08ee`](https://github.com/radumarias/minikv-full/commit/66b08ee) Record the deep run
* 17:22 [`0402bac`](https://github.com/radumarias/minikv-full/commit/0402bac) Record the runs of the checks
* 17:34 [`926ed9d`](https://github.com/radumarias/minikv-full/commit/926ed9d) Review the first build of backup: the unfinished folder opens too early
* 17:35 [`76acd66`](https://github.com/radumarias/minikv-full/commit/76acd66) Test that nobody else can open a copy before it has its name
* 17:35 [`2c0030a`](https://github.com/radumarias/minikv-full/commit/2c0030a) Open the copy to others only once it has its name
* 17:42 [`223849c`](https://github.com/radumarias/minikv-full/commit/223849c) Record the second attempt
* 17:42 [`b38bfb6`](https://github.com/radumarias/minikv-full/commit/b38bfb6) Record the comparison
* 17:49 [`cc136d5`](https://github.com/radumarias/minikv-full/commit/cc136d5) Record the runs of the checks
* 17:58 [`2c53180`](https://github.com/radumarias/minikv-full/commit/2c53180) Review the second build of backup: ready for the person
* 17:58 [`c7823f9`](https://github.com/radumarias/minikv-full/commit/c7823f9) Approve backup
* 18:05 [`5f42263`](https://github.com/radumarias/minikv-full/commit/5f42263) Record the runs of the checks
* 18:06 [`d5d932e`](https://github.com/radumarias/minikv-full/commit/d5d932e) Merge backup
* 18:06 [`240db50`](https://github.com/radumarias/minikv-full/commit/240db50) Mark issue 9 as done

</details>

### 10. Count

Say how many keys there are, all of them or those that start alike. [The request in full](issues/0010-count.md), [what the person accepted](human/changes/0010-count.md), [what changed and how it was reviewed](timeline/pulls/count.md).

From 18:06 to 19:01, [all changes at once](https://github.com/radumarias/minikv-full/compare/240db50...e12bbf5).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F24, `count` was stricter than `scan`.** With one damaged page, one would have refused and the other not. Found by the check for clashes, before any code, changed in [`05311e9`](https://github.com/radumarias/minikv-full/commit/05311e9).

<details><summary>18 commits</summary>

* 18:06 [`1c5822c`](https://github.com/radumarias/minikv-full/commit/1c5822c) Issue 10
* 18:07 [`d04c368`](https://github.com/radumarias/minikv-full/commit/d04c368) Propose count
* 18:08 [`05311e9`](https://github.com/radumarias/minikv-full/commit/05311e9) Put the person's answers into the proposal of issue 10
* 18:09 [`705dc0f`](https://github.com/radumarias/minikv-full/commit/705dc0f) Accept count
* 18:10 [`063be8f`](https://github.com/radumarias/minikv-full/commit/063be8f) Test count, and name the new version of N9
* 18:11 [`314a702`](https://github.com/radumarias/minikv-full/commit/314a702) Count the keys
* 18:22 [`d7ef52f`](https://github.com/radumarias/minikv-full/commit/d7ef52f) Say how long count takes
* 18:24 [`17e37a1`](https://github.com/radumarias/minikv-full/commit/17e37a1) Promise the hidden tests of count
* 18:24 [`455d149`](https://github.com/radumarias/minikv-full/commit/455d149) Take in the promise of the hidden tests
* 18:30 [`2f83c07`](https://github.com/radumarias/minikv-full/commit/2f83c07) Record the deep run
* 18:31 [`8f9a36b`](https://github.com/radumarias/minikv-full/commit/8f9a36b) Record the comparison
* 18:38 [`eed4bdf`](https://github.com/radumarias/minikv-full/commit/eed4bdf) Record the attempt
* 18:45 [`2b56895`](https://github.com/radumarias/minikv-full/commit/2b56895) Record the runs of the checks
* 18:53 [`de43018`](https://github.com/radumarias/minikv-full/commit/de43018) Review the first build of count: ready for the person
* 18:54 [`24085f5`](https://github.com/radumarias/minikv-full/commit/24085f5) Approve count
* 19:01 [`01dfaac`](https://github.com/radumarias/minikv-full/commit/01dfaac) Record the runs of the checks
* 19:01 [`23bb085`](https://github.com/radumarias/minikv-full/commit/23bb085) Merge count
* 19:01 [`e12bbf5`](https://github.com/radumarias/minikv-full/commit/e12bbf5) Mark issue 10 as done

</details>

### 11. A long list in parts

Read a long list piece by piece. [The request in full](issues/0011-page.md), [what the person accepted](human/changes/0011-page.md), [what changed and how it was reviewed](timeline/pulls/page.md).

From 19:02 to 20:05, [all changes at once](https://github.com/radumarias/minikv-full/compare/e12bbf5...6380429).

**Model and effort:** coding agent, checking agent and played person: the same model, high effort.

**Found while building**

* **F25, Half a list taken for a whole one.** "Until nothing comes any more" is also what trouble looks like to a script. The page now says how to tell them apart. Found by the check for clashes, before any code, changed in [`5a946eb`](https://github.com/radumarias/minikv-full/commit/5a946eb).
* **F26, An old test that fails by chance.** It was red once, and never again in 67 runs. It asks a sleeping node too early. It is written down and not fixed. Found by the review, changed in [`6380429`](https://github.com/radumarias/minikv-full/commit/6380429).

<details><summary>18 commits</summary>

* 19:02 [`c364883`](https://github.com/radumarias/minikv-full/commit/c364883) Issue 11
* 19:02 [`de577c2`](https://github.com/radumarias/minikv-full/commit/de577c2) Propose a list in parts
* 19:03 [`5a946eb`](https://github.com/radumarias/minikv-full/commit/5a946eb) Put the person's answers into the proposal of issue 11
* 19:04 [`0d66980`](https://github.com/radumarias/minikv-full/commit/0d66980) Accept a long list in parts
* 19:05 [`31a70d0`](https://github.com/radumarias/minikv-full/commit/31a70d0) Test a list in parts
* 19:07 [`e784267`](https://github.com/radumarias/minikv-full/commit/e784267) Print a list in parts
* 19:13 [`6ae6ec4`](https://github.com/radumarias/minikv-full/commit/6ae6ec4) Promise the hidden tests of a list in parts
* 19:13 [`51f0b10`](https://github.com/radumarias/minikv-full/commit/51f0b10) Take in the promise of the hidden tests
* 19:17 [`31426f7`](https://github.com/radumarias/minikv-full/commit/31426f7) Record the deep run
* 19:17 [`331ac12`](https://github.com/radumarias/minikv-full/commit/331ac12) Record the comparison
* 19:25 [`64f57c2`](https://github.com/radumarias/minikv-full/commit/64f57c2) Record the attempt
* 19:31 [`6a580d6`](https://github.com/radumarias/minikv-full/commit/6a580d6) Record the runs of the checks
* 19:57 [`19bfd43`](https://github.com/radumarias/minikv-full/commit/19bfd43) Review the first build of a list in parts: ready for the person
* 19:57 [`493c0c6`](https://github.com/radumarias/minikv-full/commit/493c0c6) Approve page
* 20:05 [`03cdd98`](https://github.com/radumarias/minikv-full/commit/03cdd98) Record the runs of the checks
* 20:05 [`0054b95`](https://github.com/radumarias/minikv-full/commit/0054b95) Merge a list in parts
* 20:05 [`56a067a`](https://github.com/radumarias/minikv-full/commit/56a067a) Mark issue 11 as done
* 20:05 [`6380429`](https://github.com/radumarias/minikv-full/commit/6380429) Write down that an older test asks a sleeping node too early

</details>

## What it cost

Cost and time are measured for each step. The cost is at list price. Waiting for the user isn't counted, and neither is the AI that played the user.

| Step | Model and effort | AI | Time the AI worked | Tests and checks | From request to finished | New weak spots | Clean code | Lines of program / tests |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **1. The store:** put, get, delete, scan, load and compact on one computer | the same, high | $17.25 | 38 min | 53 min | 58 min | 11 points | 3.38 | 931 / 1,603 |
| **2. Three changes:** keys that end by themselves, many writes at once or none, and files that stay small | the same, high | $31.41 | 52 min | 85 min | 1 h 50 min | 5 points | 3.38 | 1,172 / 4,693 |
| **3. Several computers:** three or more nodes with the same data, which go on when one breaks | the same, high | $47.00 | 87 min | 3 h 18 min | 3 h 53 min | 10 points | 3.71 | 2,999 / 11,060 |
| **4. Two changes:** change a value only if nobody was faster, and keys that end on all nodes | the same, high | $41.18 | 58 min | 4 h 27 min | 4 h 28 min | 2 points | 3.75 | 3,222 / 14,467 |
| **5. Four changes:** repair a damaged store, make a copy, count, and read a long list in parts | the same, high | $46.54 | 74 min | 5 h 34 min | 6 h 3 min | 7.5 points | 3.42 | 3,849 / 20,698 |
| **All together** | | **$183.38** | 5 h 10 min | 15 h 37 min | **17 h 13 min** | **35.5 points** | 3.53 | |

## What this doesn't show

* Each way was built once. A few points or a few tenths between two of them say nothing.
* One and the same model, at high effort, built, reviewed, played the user and sorted the mistakes. It can miss the same things everywhere. For the attacker and the judges neither is recorded.
* The attacker and the judges didn't know which way had made what. The one that sorted the mistakes and gave the points did.
* Where it says "simulated", a simulated disk showed the mistake. No real computer lost its power.
* The list holds what was found. There can be more.
