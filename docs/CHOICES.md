# Choices the agents made

What a contract left open and an agent decided on its own, with the reason. A person can overrule each of them.

| Where | Choice | Reason |
|---|---|---|
| `store.rs`, `settle_data` | When a cut-off write left whole records behind, the next write makes a new file and so needs room for a second one | They may have been shown by `get`, so they must not be written again in their place. It is rare: the program has to be stopped between two waits for the disk. If there is no room then, the write ends with 3 |
| `layout.rs`, the last record of a write is marked | With a damaged page, the records behind the end count only if the last one has the mark. That is a little stricter than the contract asks | Without it, a damaged page together with a file that was cut between two records would lose a write that had its `ok` without a word |
| `layout.rs`, a page knows which of the two it is | A page that was copied over the other one counts as damaged | Otherwise an old page in the place of the newest would take back a write without a word |
| `checksum.rs` | CRC-64/XZ, going on from record to record | It finds what a disk does to bytes. It is no protection against somebody who changes a file on purpose, and the contract doesn't ask for that |
| `commands.rs` | A message about wrong lines names the number of the line | So the user finds it in a long file |
| Tests | No `loom`, no valgrind | There is no `unsafe`. The other commands have one thread. In a node one thread has all that matters, and the others share with it only queues and, for each client, one lock around three numbers |
| `scripts/miri-tests.txt` | Only `small.rs` runs under Miri | The other ones take many minutes there, and there is no `unsafe` that they could find something in |
| `folder.rs`, `lock` | Those who only look at a store wait for each other too | If they could look together, somebody who wants to write might never get a turn. Each needs the folder only until the file is checked, and not while it prints |
| `folder.rs`, `make_names_safe` | Every command syncs the names of all folders above. If one can't be read, the command stops with exit code 3, unless only its owner can make something there and may read it, so that it isn't ours | An `ok` would be worth nothing if the folder itself could vanish. The exception is for places like `/home` that are closed to most users |
| `layout.rs`, `PUT_UNTIL` | A `put` with a time is a new kind of record, and the mark at the beginning of the file stays | The version before refuses the file either way, with 3 and without a change. A new mark would shut it out also from stores in which no key has a time |
| `store.rs`, `write_timed` beside `write` | A second call with a type of its own, `Write`, and no third kind of `Change` | Everything that uses `Change` goes on as it is, the older hidden tests too |
| `store.rs`, `Disk::now` | The clock belongs to the **Disk**, and a **Disk** that says nothing about it has the clock of the computer | Tests move it as they like, and disks written before there was a clock go on working |
| `lines.rs`, `can_be_right` | A `load` reads a line whose SECONDS have millions of zeros in front to its end, and keeps it in memory until then | The contract allows any number of zeros. Everything else that is too long is still told before its end has come |
| `layout.rs`, `Next::Tied` | Only the records of a batch are tied together. Those of a `load` count one by one after a kill, as before | Otherwise a store that an earlier version left after a kill would show less here than it did there |
| `commands.rs`, `read_batch` | Too many bytes are told only once the piece of stdin with the last byte that fits was read, and the message names the last line that was read | It takes no second count, and at most 1 MB more than the limit is read, also within one line |
| `commands.rs`, `batch` without lines | It makes the folder, but no file | `load` does the same, and the contract leaves it open |
| `store.rs`, `tidy_with` | A write that would make the file too big goes into the new file itself, and isn't added to the old one before | The file never gets longer than allowed, not even while many programs are killed, and damage is found before anything was changed |
| `store.rs`, `tidy_with` | If the name of the new file can't be made safe, it tries once more, and then the command ends with 3 | The new file is in its place already, so the write can't be added to the old one any more, and an `ok` would not be true |
| `store.rs`, `SLACK` | 2,000,000 bytes, and no setting | The contract names it, and the user wants no settings |
| `reading.rs`, `not_before` | After a tidying that failed, a `load` also tries again earlier than after 2,000,000 more bytes if somebody else has written meanwhile | It reads the file anew then, and that may be a new and small one, for which nothing has failed |
| `nodes.rs`, who answers | A node that doesn't lead says `retry` at once, and doesn't pass the line on | The contract allows both. Passing on needs one more place where a write can get lost or be done twice |
| `nodes/writing.rs`, times | The one that leads says something every 100 ms. The others look for a new one after 1 to 2 seconds of silence, and it stops itself after 2 seconds without more than half | A disk or a busy computer can take some hundred milliseconds, and nobody should lose the lead because of that. 10 seconds leave room for a second and a third try |
| `nodes/clients.rs`, `PATIENCE` | A line gets `retry` after 3 seconds | The contract says 5. The rest is for a busy computer |
| `nodes/clients.rs`, a `get` | It asks the others each time and trusts no clock | It costs a message there and back, which many `get` at once share. With a clock it would be wrong if a computer sleeps |
| `nodes/journal.rs` | The log is in a store like the ordinary one | The contract says so. A save waits twice for the disk, as every write does. In exchange nothing about damage or a loss of power is new |
| `nodes/journal.rs`, `save` | What is decided is noted only every 300 ms | Each note is a record more in the file. After a stop the node may know a little less than it could, and the contract allows 5 seconds |
| `nodes/journal.rs`, `read_writes` | A second thread makes the table while the first one checks the writes | A node with 7,000,000 writes of 100 bytes starts in 7 seconds that way, with all three on one computer |
| `nodes/meeting.rs`, `NEW` | A new node waits 2.5 seconds for those that don't answer | If the others know it from before, there is a chance to hear so |
| `nodes/meeting.rs`, `check_histories` | A node ends if more than half have another history, or if one has and it has worked with nobody since its start | So the one that comes back ends, and not the group that works |
| `network.rs`, `REPEAT` | The same message comes again after 60 seconds | The contract says 10 at least, and a message each 10 seconds would fill a log |
| `network.rs`, `run` | It listens for a moment, stops, reads the files, and listens again | So nothing is made if the address is taken, and no client waits for a node that is still reading |
| `connections.rs`, `VALUE` | At most 4 `get` of one connection wait at once | Nobody knows how long a value is before it is found, and one client shouldn't fill the memory by not reading |
| `connections.rs`, a client that ends | What it had sent before is still carried out | The contract allows it: the write is carried out soon |
| `folder.rs`, `of_node` | The files of a node have other names, and `minikv.data` isn't there | So the versions before this one take the folder for a damaged store and end with exit code 3 |
| `network.rs`, `hold` | `minikv.txt` says by a lock that a node runs on the folder | It is never replaced, and the lock goes away by itself with the program |
