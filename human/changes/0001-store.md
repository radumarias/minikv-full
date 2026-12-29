> **HUMAN PART, AI-SIMULATED.** An AI plays the person here. The agent that proposed the contract put this page together from the person's written answers.

# 1. The store

The contract: [Store](../contracts/store.md). The issue: [0001-store](../../issues/0001-store.md). What a page like this has to hold comes from [the start](../sources/README.md#start).

## The brief

> I need a small program that keeps keys and values on my disk: put, get, delete, list them, and read many changes from a file. It's for my own scripts. When it says `ok`, the data has to be there, also if the program is killed or the power goes a moment later. If a file is damaged, tell me. Never give me a wrong answer as if nothing had happened. `compact` makes the files small again after many changes. A hundred thousand keys should be no problem.

## The guesses and the answers

| Guess of the agent | What the person said |
|---|---|
| 1. One damaged place stops the whole store, also for keys that it doesn't touch, and there is no command to repair it | "Yes. One damaged place stops the whole store with exit code 3 for every command, nothing is changed in the files, and I need no command to repair it for now." |
| 2. What a cut-off write leaves behind is no damage and isn't mentioned. Each write waits for the disk twice for that | "Yes. [...] If the two can't be told apart, rather tell me: something that was answered with `ok` must never vanish without a word." |
| 3. A `load` stops at the first wrong line with exit code 2, and what came before stays done | "Yes." |
| 4. Several programs at once wait for each other, and a `load` lets others in between its lines | "Yes. Waiting is fine, and an error would be fine too, as long as nothing is lost or mixed. Gaps in the numbers of a `load` are fine then." |
| 5. Files grow until somebody says `compact` | "Yes, only when I say `compact`. It may need as much free room again as the data, and if it's stopped in the middle, nothing may be lost." |
| 6. Each command reads the whole file. 10 seconds for a `load` of 100,000 lines, 1 second for everything else | **Corrected:** "The limits are tighter than I need: [...] write 5 minutes and 5 seconds. Never give up safety for speed." |
| 7. A lost data file is told, thanks to `minikv.txt`. If both are gone, the store is empty | "Yes, tell me when the data file is lost. If both files are gone, an empty store is fine." |
| 8. The last line counts without a line break, `put K` without a space behind K is wrong, a carriage return belongs to the value | "Yes to all three." |
| 9. Folders above `<dir>` are made too, an empty `<dir>` is typed wrong | "Yes to both." |
| 10. If an answer can't be written to stdout, the exit code is 3, also for `scan` before `head -1` | "Yes." |
| 11. An empty or too long key is exit code 2 for `get` too | "Yes, 2 for `get` too." |

## The clashes and the answers

Another agent checked the proposal. The agent that proposed it got only the answers, so the left column says which place it took them to be about.

| Where | What the person said | What it became |
|---|---|---|
| 1. One of the two pages is damaged, and a write stands behind the end that the other one names | "A whole, matching write behind the end counts, and if there is none, it is damage. The store has to work again after a power cut, and an answered write must not vanish without a word." | Constraints on the two pages, S11 |
| 2. What `get` has shown is safe, also if the write that it shows was cut short | "Keep the promise as it is, also for the names of files and folders. A few milliseconds more for each command are fine." | S1 as it was, and a constraint |
| 3. Stdout was closed before the start | "If I close stdout myself, I don't want to see the answer." | A constraint: as usual, with the usual exit codes |
| 4. A store that is being made | "A half made store should never exist. And `minikv.txt` has to be safe before the first `ok`." | A constraint |
| 5. What a write left on a disk that reported an error | "Never build on what a failed write left there, write it again. An `ok` has to be true also after the disk had an error." | Constraints on writing again, and on what a **Disk** promises |
| 6. `get` and `load` whose answers nobody reads | "a `get` or a `load` whose answers nobody reads holds up nobody." | S9 |
| 7. Lines with too much in them, and a `<dir>` that is a file | "`del a b`, and `compact` with something behind it, are wrong lines: stop there with 2. If `<dir>` is a file and not a folder, that is trouble: exit code 3, also for `get` and `scan`, and the file stays as it is." | S5, S8 |

One more wish: "no other output. When all goes well, nothing stands on stderr either, there are no colors and no version command. My own other files in the folder are left alone, as you wrote." It became S13.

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

## Accepted

By the simulated person, 2026-12-29 23:05 UTC. The source: [store-yes](../sources/README.md#store-yes).

"Yes, build it like this. My answers are in it. To your three questions:"

1. "Yes, that is how I meant it: if stdout was closed before the start, all goes on as usual. If the reader goes away in the middle, it is 3."
2. "That's fine. A write that never got its `ok` may be there or not. What got its `ok` has to stay."
3. "That's fine too, as long as each line is there whole or not at all, and never one without those before it."
