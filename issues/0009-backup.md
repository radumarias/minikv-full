# 9. Backup

**Done.** It is merged: [the text of the change](../timeline/pulls/backup.md).

What the user wrote:

> I want a copy of a store that I can take to another disk. `minikv <dir> backup <folder>` makes it. The copy is a store of its own: it holds exactly what was in the first one at that moment, and every command works on it. If something goes wrong on the way, I must never take a half copy for a good one. It never overwrites anything that is already there. It prints `ok N`, where N is the last write in the copy. For example, after ten writes, `minikv mydir backup /mnt/usb/monday` prints `ok 10`, and `minikv /mnt/usb/monday get k3` prints what mydir has.

`INTERFACE.md` has a new version with this in it.

The contract: [Store](../human/contracts/store.md) and [Nodes](../human/contracts/nodes.md), once it is accepted. Until then it is the patch in [docs/proposals/0009-backup](../docs/proposals/0009-backup/README.md). New are S23, S24 and S25. N9 gets a version 4, which says what `backup` does in the folder of a node.

## Acceptance criteria

1. **S23** *Given* ten writes with a `del` and an overwritten key among them, *when* somebody says `minikv mydir backup copy`, *then* it prints `ok 10`, `scan` prints the same in both folders, `put k 1` in the copy prints `ok 11`, and `scan` in `mydir` and all its files are as before. After `put other 2` in `mydir` the copy doesn't have `other`.
2. **S23, S14** *Given* `put a 1`, `put b 1 ttl 3` and `put c 1 ttl 1000`, *when* a copy is made 1 second later, *then* `scan` shows all three there, and 3 seconds after that only `a` and `c`, as in the first store.
3. **S24** *Given* a store, *when* FOLDER is a store, an empty folder, a folder with other files, a file, a name in a folder that isn't there, `mydir` itself or a name anywhere inside it, *then* `backup` prints nothing on stdout, ends with 3, and every file and folder is as it was. *When* FOLDER is the empty name or missing, *then* the exit code is 2.
4. **S24, S11** *Given* a folder that isn't there, one without a store, or a store with a changed byte in a value, *when* somebody says `backup copy` there, *then* it ends with 3 and nothing is made.
5. **S24** *Given* a store with 50,000,000 bytes, *when* `backup` is killed with `kill -9` at any moment, or the disk for the copy is full or fails, *then* there is no FOLDER, or `scan` shows there exactly what the first store has. After a kill the same `backup` said again prints `ok N`, unless the whole copy is in `copy.unfinished` already: then it ends with 3, and that copy stays as it is. After an error nothing of the copy is left, as far as the disk still lets it.
6. **S23, S9** *Given* a store with 100,000 keys, *when* `load` and `batch` write into it while `backup` runs, again and again, *then* every copy is what the store held right after write N, no `batch` is in it by halves, and no write that got its `ok` is missing in the first store.
7. **N9, S23** *Given* a node that was stopped 5 seconds after its last write, *when* somebody says `backup copy` on its folder, *then* the exit code is 0, `scan` and `put` work on the copy, `scan` shows what it shows in the folder of the node, a key with a time ends in the copy, too, and no file of the node changed. While the node runs, `backup` ends with 3 and makes nothing. If nobody ever wrote into the node, `backup` prints `ok 0`, and the copy is an empty store that works.
8. **S25** *Given* a store that only its owner can read, because of the rights of its folder, of a folder above it or of its files, *when* a copy is made in a folder that is open to all, *then* nobody else can read the copy, nor at any moment what is in `copy.unfinished`. *Given* a store that everybody can read, *then* the copy has the rights of a new store.

## Guesses

What the brief and `INTERFACE.md` don't say, the most expensive first.

1. **The copy holds only what is there now.** Values that were replaced or deleted are not in it. That makes it small, but `repair` can't take the copy back to a moment before the `backup`: if a byte of what was copied gets damaged there, it says so with exit code 3.
2. **The folder in which the copy is to stand must be there already.** `put` makes missing folders above the store, and `backup` doesn't: if the stick isn't plugged in, `backup /mnt/usb/monday` ends with 3 instead of filling the wrong disk.
3. **What a killed `backup` had begun is left over beside it** as `monday.unfinished`, and takes room there. `monday` itself is never there before it is whole. The next `backup` to `monday` uses that folder again, and you can delete it at any time. *The person: not if there is a whole store in it, then it is exit code 3.*
4. **An empty folder counts as already there,** too, with exit code 3.
5. **Nobody waits while it copies,** so what others write meanwhile isn't in the copy. It has one moment, soon after it was started.
6. **From the folder of a stopped node** it makes an ordinary store. N is the last write that this node knows to be safe on more than half. If the node has newer ones, a line on stderr says so, with exit code 0, as with `scan`.
7. **Other files in the folder are not copied,** also not what `repair` has put aside.
8. **The copy may stand inside the folder of the store.** It is one more folder there, and nobody looks at it. *Corrected by the person: that is refused with exit code 3.*
9. **The clock of the computer that has the copy decides there when a key ends.**
10. **Who may read the copy.** *Missing in the proposal, and the person said it: like a new store or like the original, but never more open than the original.*
