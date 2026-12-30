# 8. Repair

**Done.** It is merged: [the text of the change](../timeline/pulls/repair.md).

What the user wrote:

> When a store is damaged, every command refuses to work, and I'm stuck. I want `minikv <dir> repair`. It keeps every write up to the first one that can't be read any more, and after that the store works again. It prints `ok N`, where N is the last write that it kept. It must never destroy anything: the damaged files stay in the folder, under other names. On a store that is fine it changes nothing and prints `ok` with the last number too. For example, ten writes, and then the seventh gets damaged on the disk: `repair` prints `ok 6`, and `get` and `put` work again.

`INTERFACE.md` has a new version with this in it.

The contract: [Store](../human/contracts/store.md), once it is accepted. Until then it is the patch in [docs/proposals/0008-repair](../docs/proposals/0008-repair/README.md). New are S21 and S22. S1 and S3 (version 3 and 2) say that a `repair` can take writes and their numbers back, S11 (version 2) that it is the one command that works on a damaged store, S13 (version 2) that it may say on stderr what is lost, S18 (version 2) that what it puts aside doesn't count in the size of the files, and N9 (version 3) that it doesn't work in the folder of a node. S15 (version 4) says about the files only that every earlier version can go on with them.

## Acceptance criteria

1. **S21** *Given* ten `put` one after the other, each with a key and a value of its own, *when* a byte of the seventh value is changed in `minikv.data`, *then* `get`, `scan` and `put` end with 3, `repair` prints only `ok 6` on stdout with exit code 0, and a line on stderr that says what was lost, `scan` shows exactly the first six, and `put k 1` prints `ok 7`.
2. **S21** *Given* a new store, a `load` with ten lines and three more `put`, *when* `minikv.data` is cut short in the middle of the seventh value, *then* `repair` prints `ok 6`. *When* a byte of the first value is changed instead, *then* it prints `ok 0`, `scan` prints nothing, and the next `put` prints `ok 1`.
3. **S21, S16** *Given* `put a 1`, a `batch` with `put a 2`, `put b 2` and `put c 2`, and `put d 1`, *when* a byte of the value of `c` is changed, *then* `repair` prints `ok 1` and `scan` shows only `a` with `1`.
4. **S21, S22** *Given* a store after `put a 1`, `put a 2`, `put b 1`, `compact`, and then `put c 1`, `put a 3` and `put d 1`, *when* a byte of the value `3` is changed, *then* `repair` prints `ok 4` and `scan` shows `a` with `2`, `b` with `1` and `c` with `1`. *When* a byte of the value of `b` is changed instead, *then* `repair` prints nothing on stdout, says something on stderr, ends with 3, and every file is as it was.
5. **S21** *Given* a store with ten writes, *when* the first 8192 bytes of `minikv.data` are overwritten with zeros, *then* `repair` prints `ok 10`, and `scan` shows what it showed before. *Given* ten `put`, *when* one byte of the 43 behind those 8192 is changed, *then* `repair` prints `ok 10`, too, and `scan` shows what it showed before.
6. **S22** *Given* a damaged store that `repair` has brought back, *when* it is damaged and repaired once more, *then* `minikv.damaged-1` and `minikv.damaged-2` hold the damaged files byte for byte, also after a `compact` and more writes. *Given* a store without damage, *then* `repair` prints `ok` with the last number, nothing on stderr, and no file is made or changed. *Given* an empty folder, a folder without a store, or none, *then* it prints nothing on stdout, ends with 3, and nothing is made. *Given* the folder of a node, *then* it ends with 3 and changes nothing.
7. **S22** *Given* a damaged store, *when* `repair` is killed, or the power goes, or the disk refuses something or is full, at any moment, *then* `minikv.data` is the damaged one, byte for byte, or the store is repaired, the next `repair` prints the same `ok N` as one that wasn't disturbed, and there is only one `minikv.damaged-` file.
8. **S21, S14, S15** *Given* `put a 1`, `put b 1 ttl 2` and `put c 1`, and 3 seconds later a changed byte in the value of `c`, *then* `repair` prints `ok 2` and `scan` shows only `a`. *Given* a store of the version before this one with ten single `put`, *when* a byte of the seventh value is changed, *then* `repair` prints `ok 6`.

## Guesses

What the brief and `INTERFACE.md` don't say, the most expensive first.

1. **New files begin with 43 bytes that the first version wouldn't have written.** They say which number the store has where. Every earlier version still reads the file and goes on with it, but S15 said until now that such a version could have written the very same bytes. Three older tests compare the bytes (two hidden ones, for `ttl` and for `batch`, and one of the builder's), and would have to ask instead whether an earlier version can go on. Without these bytes, `repair` would have to refuse much more often: whenever a file was cut short, or more than one write or both pages are damaged, because then nobody can say for sure which number a write had.
2. **Stores that you have today get less from it,** until their next `compact` or tidying. Your example works there too. But if such a file was cut short long before its end, or several writes are damaged, `repair` says so with exit code 3. *The person: "Exit code 3 is better than a guess."*
3. **Everything after the first damaged write goes, also what could still be read,** and also if the damaged value was replaced or deleted long ago. So one bad byte in an old write can cost many good ones. They are still in the file that was put aside, but no command gets them out.
4. **Nobody tells that writes were lost.** `repair` prints only `ok 6`, and stderr stays empty as with every `ok`. Whoever wants to know how many are gone has to know the number from before. *Corrected by the person: a line on stderr says what was lost, also with exit code 0.*
5. **It needs room for two more files as big as the damaged one,** for a moment, and for one more afterwards. It copies the damaged file and doesn't only rename it. So there is no moment at which the store is neither damaged nor repaired. *Corrected by the person: as much free room as the data, but not twice as much. The damaged file gets a second name now and isn't copied.*
6. **The files that were put aside stay until you delete them.** They are called `minikv.damaged-1`, `minikv.damaged-2` and so on, and don't count in the promised size of the folder.
7. **If the very first write is damaged, `repair` prints `ok 0`,** and the store is empty.
8. **In a folder that isn't there or is empty it prints `ok 0`** and makes nothing. *Corrected by the person: exit code 3.*
9. **If only the two pages at the beginning are damaged, no write is lost.** `repair` then prints the last number, although the store was damaged.
10. **A write that never got its `ok` can be kept,** if it is there whole, as after a kill.
11. **It isn't for the folder of a node.** There an empty folder is the way, and the other nodes bring everything back.
