> **HUMAN PART, AI-SIMULATED.** An AI plays the person here. The agent that proposed the contract put this page together from the person's written answers.

# 9. Backup

The contract: [Store](../contracts/store.md), S23, S24 and S25, and [Nodes](../contracts/nodes.md), version 4 of N9. The issue: [0009-backup](../../issues/0009-backup.md). What a page like this has to hold comes from [the start](../sources/README.md#start).

## The brief

> I want a copy of a store that I can take to another disk. `minikv <dir> backup <folder>` makes it. The copy is a store of its own: it holds exactly what was in the first one at that moment, and every command works on it. If something goes wrong on the way, I must never take a half copy for a good one. It never overwrites anything that is already there. It prints `ok N`, where N is the last write in the copy. For example, after ten writes, `minikv mydir backup /mnt/usb/monday` prints `ok 10`, and `minikv /mnt/usb/monday get k3` prints what mydir has.

[INTERFACE.md](../../INTERFACE.md) came with the brief and says how it is used.

## The guesses and the answers

| Guess of the agent | What the person said |
|---|---|
| 1. The copy holds only what is there now, and `repair` can't take it back to a moment before the `backup` | "Fine: the copy needn't look like the original inside, and it may be smaller." |
| 2. The folder in which the copy is to stand must be there already | "Fine, exit code 3 and make nothing." |
| 3. What a killed `backup` had begun is left over as `monday.unfinished`, and the next one uses that folder again | "Fine. If there is anything of mine in `monday.unfinished`, leave it alone, as you wrote." |
| 4. An empty folder counts as already there | "Yes, refuse it, also an empty one." |
| 5. Nobody waits while it copies, so what others write meanwhile isn't in the copy | "Fine. The copy is as of one moment between two writes, and a `batch` is in it wholly or not. A `load` that runs meanwhile may also wait a moment." |
| 6. From the folder of a stopped node it makes an ordinary store, and a line on stderr says if the node has newer writes | "Fine, an ordinary store that belongs to no node. From a running node 3 is fine." |
| 7. Other files in the folder are not copied, also not what `repair` has put aside | "Yes, don't copy them: they don't count as my store." |
| 8. The copy may stand inside the folder of the store | **Corrected:** "No: refuse a FOLDER inside `<dir>`, or the same folder, with exit code 3, and make nothing." |
| 9. The clock of the computer that has the copy decides there when a key ends | "Fine. Keys with a time end there at the same moment, by the ordinary clock." |
| Missing: who may read the copy | "The rights are like those of a new store that I make myself, or like the original's, but never more open than the original. That holds for `monday.unfinished` too. On a stick that has no such rights at all, make the copy anyway." This became S25 |

## The clashes and the answers

Another agent checked the proposal. The agent that proposed it got only the answers.

| Where | What the person said | What it became |
|---|---|---|
| 1. A `monday.unfinished` in which a whole copy is already | "S24 says that other commands work in it then, and also that the next `backup` to `monday` uses the folder again. So a `put` that I made there could be wiped. My answer: `backup` uses that folder again only if there is no whole store in it. If there is one, it ends with 3, changes nothing and says so on stderr, and I give it its name or delete it myself. So `minikv monday.unfinished backup monday` is a 3 too." | S24, and criterion 5 |
| 2. "Takes away what it had made" after an error | "If the stick is pulled out in the middle, nobody can take anything away. My answer: it takes away as much as the disk still lets it, and what stays is the same as after a kill. Never something that looks like a good copy under the name FOLDER." | S24, and criterion 5 |
| 3. A copy inside the store's own folder | "Not at all, exit code 3, whatever its name is." | S24, and criterion 3 |
| 4. A store without any write | "The folder of a stopped node in which nobody ever wrote, or a store that a `repair` took back to 0, is there and is not damaged: `ok 0` and an empty store that works. Exit code 3 is for a folder that isn't there or holds no store." | S24, and criterion 7 |
| 5. The name with `.unfinished` behind it | "Slashes at the end of FOLDER don't count: `backup /mnt/usb/monday/` is the same as without the slash. A name that is too long for it: 3, and nothing is made." | S24 |

To the criteria: "3: also when FOLDER is `<dir>` itself or anywhere inside it: 3, nothing on stdout, and nothing is made. 5: \"after an error nothing of the copy is left\", as far as the disk still lets it. \"After a kill the same `backup` said again prints `ok N`\", but for the case of clash 1: if a whole copy is in `monday.unfinished` already, it is 3, and that copy stays as it is. Please add one for the rights: if only I may read the first store, nobody else may read the copy, nor what is left over with `.unfinished`. The others say what I mean."

## Acceptance criteria

1. **S23** *Given* ten writes with a `del` and an overwritten key among them, *when* somebody says `minikv mydir backup copy`, *then* it prints `ok 10`, `scan` prints the same in both folders, `put k 1` in the copy prints `ok 11`, and `scan` in `mydir` and all its files are as before. After `put other 2` in `mydir` the copy doesn't have `other`.
2. **S23, S14** *Given* `put a 1`, `put b 1 ttl 3` and `put c 1 ttl 1000`, *when* a copy is made 1 second later, *then* `scan` shows all three there, and 3 seconds after that only `a` and `c`, as in the first store.
3. **S24** *Given* a store, *when* FOLDER is a store, an empty folder, a folder with other files, a file, a name in a folder that isn't there, `mydir` itself or a name anywhere inside it, *then* `backup` prints nothing on stdout, ends with 3, and every file and folder is as it was. *When* FOLDER is the empty name or missing, *then* the exit code is 2.
4. **S24, S11** *Given* a folder that isn't there, one without a store, or a store with a changed byte in a value, *when* somebody says `backup copy` there, *then* it ends with 3 and nothing is made.
5. **S24** *Given* a store with 50,000,000 bytes, *when* `backup` is killed with `kill -9` at any moment, or the disk for the copy is full or fails, *then* there is no FOLDER, or `scan` shows there exactly what the first store has. After a kill the same `backup` said again prints `ok N`, unless the whole copy is in `copy.unfinished` already: then it ends with 3, and that copy stays as it is. After an error nothing of the copy is left, as far as the disk still lets it.
6. **S23, S9** *Given* a store with 100,000 keys, *when* `load` and `batch` write into it while `backup` runs, again and again, *then* every copy is what the store held right after write N, no `batch` is in it by halves, and no write that got its `ok` is missing in the first store.
7. **N9, S23** *Given* a node that was stopped 5 seconds after its last write, *when* somebody says `backup copy` on its folder, *then* the exit code is 0, `scan` and `put` work on the copy, `scan` shows what it shows in the folder of the node, a key with a time ends in the copy, too, and no file of the node changed. While the node runs, `backup` ends with 3 and makes nothing. If nobody ever wrote into the node, `backup` prints `ok 0`, and the copy is an empty store that works.
8. **S25** *Given* a store that only its owner can read, because of the rights of its folder, of a folder above it or of its files, *when* a copy is made in a folder that is open to all, *then* nobody else can read the copy, nor at any moment what is in `copy.unfinished`. *Given* a store that everybody can read, *then* the copy has the rights of a new store.

## Accepted

By the simulated person, 2026-12-30 16:34 UTC. The source: [backup-yes](../sources/README.md#backup-yes).

"Yes, build it like this. My answers are in it, and the criteria say what I mean."
