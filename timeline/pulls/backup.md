# Backup

Issue: [0009-backup](../../issues/0009-backup.md). Contract: [Store](../../human/contracts/store.md), S23, S24 and S25, and [Nodes](../../human/contracts/nodes.md), version 4 of N9.

Before: to copy a store you had to be sure that nobody writes while you copy the folder.

After: `minikv <dir> backup FOLDER` makes FOLDER, a store of its own with everything that is there at that moment, and prints the number of the last write that is in it. Others can write meanwhile. The folder gets its name only when the copy is whole and safe, and nobody else can read more of it than of the store. It works also for a node that is stopped, and the copy of that is an ordinary store.

**How.** Only what is there now is written into a new file, as in a `compact`, and with the same number. All of it happens in `FOLDER.unfinished`, which nobody else can open. "A backup" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) has more, and the choices are in [CHOICES.md](../../docs/CHOICES.md).

**What moved.** What writes the small file of a `compact` was in `store.rs`, and is in `copying.rs` now, because both need it. It does the same as before.

**A message that changed.** A folder with `minikv.txt` and without `minikv.data` was called damaged, and still is. The message says now that a backup may not have been finished there.

**How it was tried out.** An error, a disk that stays broken, a kill and a loss of power at every call on the disk of the copy: each time it is whole or it can't be opened. With the real program: `kill -9` at random moments and at the worst ones, no room, folders of others in the way, six at once for the same name, and others who write, tidy or make a folder with that name while the backup stands still in the middle. Who may read the copy was tried out with another user.

**What it costs.** Nothing for who doesn't use it. A backup needs room for what a `compact` would leave, and it goes through all values once.

**What can't be ruled out.** If somebody makes an empty folder with the name FOLDER in the few microseconds between the last look and the rename, the copy takes its place. A folder with anything in it stays.

**What the first review found.** The folder got the rights of the store before it got its name. So a kill between the two could leave `FOLDER.unfinished` open to others. It gets its rights last now, and a new test looks at them all the time while a hundred copies are made.

**Failed attempts:** none.

**Undo:** the command is the switch. The copies are ordinary stores, and every earlier version can use them.
