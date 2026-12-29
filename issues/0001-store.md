# 1. The store

**Done.** It is merged: [the text of the change](../timeline/pulls/store.md).

What the user wrote:

> I need a small program that keeps keys and values on my disk: put, get, delete, list them, and read many changes from a file. It's for my own scripts. When it says `ok`, the data has to be there, also if the program is killed or the power goes a moment later. If a file is damaged, tell me. Never give me a wrong answer as if nothing had happened. `compact` makes the files small again after many changes. A hundred thousand keys should be no problem.
>
> For example, `minikv shop put milk 2` prints `ok 1`, then `minikv shop get milk` prints `2`. The exact commands are in `INTERFACE.md`.

The contract: [Store](../human/contracts/store.md), once it is accepted. Until then it is the patch in [docs/proposals/0001-store](../docs/proposals/0001-store/README.md).

## Acceptance criteria

1. **S1, S2** *Given* a `load` that has printed `ok 1` to `ok 500`, *when* it is killed with `kill -9` in the middle of its work, *then* every write that got its `ok` is there, the store is the one after the first M lines for some M of at least 500, and the next `put` prints `ok` with M + 1. And *given* a store with many replaced values, *when* a `compact` is killed in the middle, *then* `scan` prints the same as before, and the next `put` gets the next number.
2. **S3, S4** *Given* a new store, *when* somebody says `put milk 2`, `put milk 3`, `del bread`, `get milk`, `get bread`, *then* the answers are `ok 1`, `ok 2`, `ok 3`, `3`, and nothing with exit code 1.
3. **S5** *Given* a `load` that gets the lines `put a 1`, `put b two words`, `putt c 3`, `put d 4`, *when* it ends, *then* it has printed `ok 1` and `ok 2`, its exit code is 2, `get b` prints `two words`, and neither `c` nor `d` is there. And *given* a `load` whose stdin stays open, *when* one line comes, *then* its `ok` comes before the next line is sent. And *given* the lines `put a 1`, an empty line and `put b 2`, *then* only `a` is there and the exit code is 2. And *given* `put a 1` without a line break at its end, *then* `a` is there and the exit code is 0.
4. **S6** *Given* a store in which 100 keys were each written 1000 times with values of 100 bytes, *when* somebody says `compact`, *then* it prints `ok 100000`, `scan` prints the same as before, and all files together have at most 10,000 bytes and for each key its bytes, 100 and 32 more.
5. **S7, S8** *Given* no folder `shop`, *when* somebody says `minikv shop get milk`, `minikv shop scan` or `minikv shop put milk`, *then* the exit codes are 1, 0 and 2, stdout stays empty, and there is still no folder `shop`. And *given* a store, *when* somebody puts something under a key of 1025 bytes or under an empty key, *then* the exit code is 2 and nothing is stored.
6. **S9** *Given* ten programs that each `put` 20 keys of their own into the same new folder at the same time, *when* all have ended, *then* all 200 writes are there, and the numbers they printed are 1 to 200, each once.
7. **S11** *Given* a store with `milk` = `2` and `bread` = `3`, *when* any one byte of `minikv.data` is changed, or the file is cut at any place, or it is removed, *then* `get milk` prints `2`, or it prints nothing, names the file on stderr and ends with exit code 3. It prints `2` only if the damaged place no longer counts or can be made up for with certainty.
8. **S12** *Given* a store with one key and a disk with no room left, *when* somebody puts a value that doesn't fit, *then* the exit code is 3, there is no `ok`, and `get` still finds the first key. Once there is room, `put` works and prints `ok 2`. The same for a `compact` that doesn't fit: exit code 3, and everything is as before.

S13 goes with all of them: with exit code 0 or 1, stderr is empty. S10 is measured with the release build. Whether the power can really go at any moment, no test can see from outside: it is simulated with a **Disk** that loses what wasn't synced.

## Guesses

What the user didn't say and the proposal fills in. The most expensive one comes first. The answers are on the page of the change, human/changes/0001-store.md.

1. **One damaged place stops the whole store.** Every command then says exit code 3, also a `get` of a key that isn't touched by it, because the damaged place could have held a newer value of just that key. There is no command that repairs or skips. The user needs a copy of the folder.
2. **What a cut-off write leaves behind is not damage.** After a kill or a loss of power the next command works at once and says nothing about it. To tell the two apart for sure, each write waits for the disk twice, so a single `put` takes about twice as long as it could. In a `load`, lines that are already there share the wait.
3. **A `load` is not all or nothing.** It stops at the first wrong line with exit code 2, and what came before it stays done. The same after a kill.
4. **Several programs at once wait for each other**, as long as it takes, and none gives up with an error. A `load` lets others in between its lines, so its numbers can have gaps.
5. **Files grow until somebody says `compact`.** It never happens by itself.
6. **Each command reads and checks the whole file, and keeps all keys in memory.** Good for a hundred thousand keys and some hundred megabytes, not for a hundred gigabytes. The numbers in S10 (10 seconds for `load`, 1 second for everything else) are ours. *Corrected by the person to 5 minutes and 5 seconds.*
7. **A lost data file is told as well.** For that there is a second small file, `minikv.txt`. If somebody removes both, the store is simply empty.
8. **In a `load`, the last line counts also without a line break at its end**, although it could have been cut off there. `put K` without a space behind K is wrong, and a carriage return belongs to the value.
9. **Folders above `<dir>` are made too.** An empty name for the folder is typed wrong, because it is most often a variable in a script that is not set.
10. **If the answer can't be printed**, because stdout is closed or on a full disk, the exit code is 3. With `scan | head -1` that is the exit code of `scan`.
11. **Too long or empty keys are typed wrong for `get` too**, so exit code 2 and not 1.
