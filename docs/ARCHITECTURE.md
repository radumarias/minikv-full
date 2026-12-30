# How the parts fit together

The contracts say what holds: the one of the [store](../human/contracts/store.md) and the one of the [nodes](../human/contracts/nodes.md). This page says where it is done. The lines `// rule: ...` in the code lead back to the rules, and [RULES.md](RULES.md) has them in a table.

```mermaid
flowchart TD
  main[main.rs, lib.rs: exit code, messages] --> commands[commands.rs: what was typed]
  commands --> lines[lines.rs: the lines of a load and a batch]
  commands --> folder[folder.rs: the real folder, and waiting for others]
  commands --> store[store.rs: open, get, write, compact]
  store --> index[index.rs: where each value stands, and when it ends]
  store --> reading[reading.rs: what counts in the file]
  store --> repairing[repairing.rs: back to the last sure moment]
  repairing --> reading
  store --> copying[copying.rs: new files with only what is there now]
  copying --> layout
  commands --> target[target.rs: the folder that a backup makes]
  target --> folder
  repairing --> layout
  store --> layout[layout.rs: pages and records as bytes]
  reading --> layout
  reading --> index
  layout --> checksum[checksum.rs]
  store -. uses a Disk .-> folder
  store -. uses a Disk .-> sim[testkit: a disk that fails on purpose]
  commands --> network[network.rs, connections.rs: threads and sockets]
  network --> nodes[nodes.rs: what a node does with what it hears]
  nodes --> meeting[nodes/meeting.rs: who is there, in which life]
  nodes --> voting[nodes/voting.rs: who leads]
  nodes --> writing[nodes/writing.rs: how writes get to all]
  nodes --> clients[nodes/clients.rs: lines, and those who wait]
  nodes --> journal[nodes/journal.rs: the log and the state on the disk]
  journal --> store
```

## A write

1. The program makes the folder if it is missing, and syncs the names of all folders above it. It waits for the lock on the folder, which readers and writers get one after the other, reads and checks `minikv.data`, and syncs it.
2. **It settles what others left.** The newest page is written once more, because a sync that went well proves nothing about bytes from before one that failed. What a cut-off write left behind the end is cut off. If whole records stand there, they count, and what is there goes into a new file. A `minikv.new` that somebody left is removed. They can't be written again in their place, because `get` may have shown them, and a loss of power could spoil them just then.
3. The records are added at the end, and synced.
4. The older of the two pages is written anew with the new number, end and checksum, and synced. Then comes `ok`.

So at any moment either both pages are whole, or one is being written, and then all records that it was going to name are safe behind the end that the other one names. `reading.rs` accepts exactly these two states and calls everything else damage.

## When the file gets too big

Before the records are added, `Store::tidy_with` works out how long the file would get, and how long it would be after a `compact`. If the first is more than twice the second and 2,000,000 bytes, nothing is added. Instead a new file gets everything that is there after the write, and takes the place of the old one in one step. So the old file is untouched until the write is safe in the new one, a batch is whole or not there, and a program that is killed meanwhile doesn't leave a longer file than before. The number goes on as if the records had been added.

If the new file can't be made and the old one is still in its place, the records are added to the old one after all, and this store tries again only after 2,000,000 more bytes. That belongs to this one file (`Found::not_before`), so it is forgotten as soon as a new file takes its place, whoever made that. Damage is no reason to go on: it is told. `compact` uses the same `Store::replace`, without anything to write.

To know the length after a `compact` without a look at every key, `Index` keeps the sum of the lengths of all records that count.

## A repair

The checksum of each record covers everything before it, so all records up to the first damaged one say for sure what the store held after each write. They don't say which numbers the writes had. That is what the first record of a new file is for (`Mark` in `layout.rs`): with the records up to byte E the store had the number B, and from there on each record is one write more. What stands before E was left by a `compact` and has no moments of its own. The record looks like a `del` of a key that nobody has, so earlier versions go on with the file.

`repairing.rs` finds the last sure moment in one of four ways:

1. The first record is whole. It says everything, also if both pages are gone.
2. The first record is damaged, and the ones behind it are whole up to the end that a page names. Then only one thing can have stood there. `find_mark` works out backwards which checksum it had (`checksum::before`), tries the end of each record for E, and stops at the one with that checksum.
3. An earlier version made the file, so there is no such record. If the end that a page names is in front of the damage, the page has the number.
4. Otherwise `count_behind` counts from the end that a page names back to the damaged record. The record behind it proves that there is only one between, because its checksum goes on from the damaged one. There has to be a record in front of the damage that no `compact` writes, such as the last one of a write, or nobody knows whether these records are moments at all.

If none of them works, nothing is touched, and the answer is exit code 3.

Then the good records are copied into `minikv.repair` behind two new pages, the damaged file gets a second name (`Disk::link`), and the new file takes the name `minikv.data` in one step. The damaged one is still there under its second name. A repair that was killed finds that name again, because the file under it has the same bytes. The records are copied as they are and not made small, so another damage later can be repaired write by write.

## A backup

`Store::backup` makes a store on another `Disk` out of what the index names. The first record says the number, so the copy goes on counting where the store was. The command holds the lock only until it has read what is there, like a `get`. After that others can write, and also tidy: the open file keeps its bytes, and a file never loses a record that somebody may be reading.

The copy is made in a folder beside its place, `FOLDER.unfinished`, that nobody else can open. A sentence in it says that a copy is being made (`BEGUN` in `copying.rs`). As long as it stands there without `minikv.data`, every command calls the folder damaged. So nobody takes it for an empty store, whatever cuts the work short. When everything is safe, `target.rs` gives the folder its name in one step. Only once that name is safe, too, the folder gets the rights that the store has for others, but none that they couldn't use there.

A folder with that second name that is there already is used only if it holds nothing but such a sentence and perhaps `minikv.new`. Then nothing in it can be missed. A lock on the folder keeps two backups from working in it at once, and goes away by itself with the program.

A stopped node has its values in its log. `Known::backup` hands them over the same way, so the copy is a plain store.

## A load

It takes what stdin has, at most about 1 MB at once, and carries out all whole lines in it as one write. It holds the lock only for that, and not while it prints or waits. After each wait it looks whether the file has changed.

## A batch

It reads all lines before it makes the folder or waits for the lock. A wrong line ends it there. Then all its records are written as one write, and every record but the last one says that it is tied to the next. That matters only behind the end that the newest page names, where a write may have been cut short: `Found::read_records` keeps tied records aside until the last one of them is there, and otherwise it stops before the first one. So the state never ends inside a batch, and the next write cuts off what is left of it. The records of a `load` aren't tied, and each of them counts for itself, as before.

## A swap

`Store::swap` looks at the clock, compares the value, and then adds the same record as a `put`. The command holds the lock from before it reads the file until the write is safe, so nobody else gets between. If the value is another one, nothing is settled or written, and the files stay as they are.

## A key that ends

The moment of the end stands in the record of the `put`, so it is written, checked and copied together with the value. Nothing happens on the disk when it comes. A write looks at the clock (`Disk::now`) when it begins, and that decides when its values end. The store also looks at the clock when it is opened, in `refresh`, `compact` and after a write, and takes what has ended out of its index then. In between, `get` and `keys` show the same moment, and that is why a `scan` never finds a key without its value. The index holds only the last write of each key, so an older value can't come back. `compact` writes what is in the index.

A record without an end looks as it did before there were ends. So the files change only for who uses them.

## A group of nodes

`nodes.rs` and what is in `nodes/` decide everything, and touch no network and no clock. Whoever holds a `Node` hands in lines and messages and calls `work` with the time. `work` does everything that has to be done, saves it in one step, and only then gives back what has to go out. So nothing that a node promises ever leaves it before it is safe, and the simulation runs the same code as the program.

**Who leads.** The nodes choose one of them for a term, which is a number that only goes up. It takes the votes of more than half, and each node votes once in a term. Nobody votes for a node whose log ends before its own. Before a node really asks for votes, it asks whether it would get them. So one that was cut off for a while doesn't disturb the others when it comes back.

**A write.** The one that leads adds it to its log and sends it to the others. Once more than half of the nodes have it on their disks, together with a write of the present term, it is decided. The leader tells the others so, and once more than half have that on their disks, too, the write is carried out and gets its `ok`. So whoever comes back later knows which writes counted. The first write of each term says only that the term began, and gets no number.

**A `get`.** It has its place behind the last write that was in the log when it came, and before the next one. The answer waits until that write is decided, and until more than half have answered a question that was sent after the `get` came. So a node that only believes that it leads can't answer. No clock is involved.

**A `swap`.** The one that leads finds out by itself whether the value is the old one. It goes by its whole log (`Table::place_ahead`), also by the writes of which nobody knows yet whether they count. If one of them doesn't count in the end, nothing counts that stands behind it, the swap included. So the log gets an ordinary `put`, and the others and the files know nothing of swaps. If the value is another one, the answer `no` waits exactly like that of a `get`: until everything in front of it is decided, and until more than half have said since then that they know nobody else who leads. What stands ahead of the table is looked at only when the first `swap` needs it, and forgotten when a node begins to lead.

**A key that ends.** The one that leads writes into the log when the value of a `put` with a time ends: what its clock says when it takes the line, and the seconds. So the end is as safe as the value, and the same for whoever leads later. But the clocks differ, and one can be set back, so no clock alone may decide that a key has ended. When a `get` or a `swap` comes, `Node::place_now` looks at the key behind the whole log. If its time is over by the clock of this computer, `Entry::Ended` goes into the log in front of the answer, and is decided like a write before anybody hears of it. The table forgets the key only when it carries out that entry, never because of a clock. So whoever leads later has the end in its log, too. A stopped node has nobody to ask, so its folder goes by the clock of its computer (`Known::open`).

**What is on the disk.** `journal.rs` keeps each write of the log and the state of the node as keys in a store of its own, the file `minikv.node`. A save is one `write_batch`, so it is there whole or not at all. The table in memory says for each key where its last `put` is in the log. The values stay on the disk.

**Everybody knows the same.** Each write in the log has a checksum of everything up to it. Two logs are the same up to a place if the checksums there are the same. That is also how a node finds out that another one has another history: something that it knows to be decided is different there. If the other one only lacks it, the two work together, but that one can't lead this node. So a node never takes back anything that it knows to be decided.

**A folder that was lost.** A node says in each of its messages in which life it is, and nobody listens to an earlier one. A node with an empty folder asks all others first. They stop to count what it said before, and tell it their newest term and how far they promised to have the log. It takes over the highest term, without a vote in it, and keeps the longest log as its floor: it votes for nobody who ends before that, and doesn't lead before it has got there itself. So a write that needed the lost folder to be decided is safe, because the others that had it are among those that were asked. If nobody has ever seen this node, it is new, and more than half are enough to begin.

[Nodes.tla](../tla/Nodes.tla) is a model of all this. The checker goes through every order of events with three nodes, two terms, two writes and one lost folder. With a mistake in it (`Mistake` in Nodes.cfg) it finds a write that is lost, two that lead at once, or a `get` that shows something old. One of the four mistakes needs other numbers, and the comment there says which. The model has no node that joins although nobody there knows it. For that there are stories of their own (`two_histories.rs`). [Swap.tla](../tla/Swap.tla) is a smaller one for swaps: many want to swap the same value, and at most one may win. It has mistakes of its own, and the checker finds all three. [Ends.tla](../tla/Ends.tla) builds on that one: a clock can say at any time that the key has ended, and once somebody was told so, nobody who asks later sees the value.

**The threads.** One thread holds the node and its files, takes everything that has come in, and calls `work` once for all of it. So many clients share one wait for the disk. Each other node has a thread that sends, with a short queue: what doesn't fit is dropped, because the node sends it again if it still matters. Each client has a thread that reads and one that writes. What one client can have waiting is limited, so one that reads nothing only stops itself.

## How it is tested

| Where | What |
|---|---|
| `crates/minikv/tests/calls.rs`, `like_reference.rs` | the calls and the program, by example and against `crates/reference` |
| `simulated.rs`, `crates/testkit`, `dst` | kills, errors and losses of power at every call, and in long random stories |
| `damage.rs`, `fuzz/fuzz_targets/damage.rs` | every byte changed, every length, and several blows at once |
| `repair.rs`, `crates/testkit/src/repairs.rs`, `dst repairs`, `fuzz/fuzz_targets/repair.rs` | damaged stores that are repaired, with trouble at every call. What is right comes from the file before the damage, which `first_version.rs` in the testkit reads apart from the program. It also makes files as the version before wrote them |
| `backup.rs` | copies of all kinds of stores and of a node, trouble at every call, a kill, no room, who may read the copy, two at once, and others who write, tidy or take the name meanwhile |
| `count.rs`, `like_reference.rs` | `count` with all kinds of keys, against `scan` with a byte changed at every place that matters, and while others put and delete ten keys at once |
| `page.rs`, `like_reference.rs` | a `scan` in parts of all lengths, with all kinds of keys, against the whole `scan`, with a byte changed at every place that matters, and while others write between the keys |
| `ends.rs`, `crates/minikv/tests/old` | keys that end, with a clock that the test moves and with the real one, and stores that the first version wrote, one of them killed |
| `batch.rs` | a batch that is killed, fails or loses its power at every call, wrong lines, and others who look at the same time |
| `tidy.rs` | the size of the files at every moment, trouble at every call of a write that tidies, no room, damage, and big stores of versions that didn't tidy |
| `swap.rs` | a value that is replaced only if it is the expected one: ten at once, four that count together, a kill, an error and a loss of power at every call |
| `nodes_by_calls.rs`, `crates/testkit/src/group.rs`, `dst nodes` | whole groups in one program, from a seed: messages that are lost, late and repeated, kills, sleep, cuts, disks that fail, lost power, lost folders, and clocks that differ and are set. All answers have to fit one order (`order.rs`), and there has to be an answer within 10 seconds |
| `nodes.rs`, `program/group.rs` | real nodes on one computer: `kill -9`, `kill -STOP`, lost folders, clients that behave badly, what is typed wrong, damage and a full disk |
| `nodes_by_calls.rs`, `crates/testkit/src/two_histories.rs`, `dst histories` | groups that begin twice, because folders were lost and those that knew it weren't there: no write with an `ok` may vanish unless a node ends with a message, and whoever is in the group that works goes on |
| `tla/Nodes.tla`, `tla/Swap.tla`, `tla/Ends.tla`, `fuzz/fuzz_targets/nodes.rs` | the models, and any lines and bytes for one node |
| `commands.rs`, `trouble.rs`, `speed.rs` | the real program: what it prints, `kill -9`, ten at once, a full disk, a hundred thousand keys |
