# How the parts fit together

The [contract](../human/contracts/store.md) says what holds. This page says where it is done. The lines `// rule: ...` in the code lead back to the rules, and [RULES.md](RULES.md) has them in a table.

```mermaid
flowchart TD
  main[main.rs, lib.rs: exit code, messages] --> commands[commands.rs: what was typed]
  commands --> lines[lines.rs: the lines of a load and a batch]
  commands --> folder[folder.rs: the real folder, and waiting for others]
  commands --> store[store.rs: open, get, write, compact]
  store --> index[index.rs: where each value stands, and when it ends]
  store --> reading[reading.rs: what counts in the file]
  store --> layout[layout.rs: pages and records as bytes]
  reading --> layout
  reading --> index
  layout --> checksum[checksum.rs]
  store -. uses a Disk .-> folder
  store -. uses a Disk .-> sim[testkit: a disk that fails on purpose]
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

## A load

It takes what stdin has, at most about 1 MB at once, and carries out all whole lines in it as one write. It holds the lock only for that, and not while it prints or waits. After each wait it looks whether the file has changed.

## A batch

It reads all lines before it makes the folder or waits for the lock. A wrong line ends it there. Then all its records are written as one write, and every record but the last one says that it is tied to the next. That matters only behind the end that the newest page names, where a write may have been cut short: `Found::read_records` keeps tied records aside until the last one of them is there, and otherwise it stops before the first one. So the state never ends inside a batch, and the next write cuts off what is left of it. The records of a `load` aren't tied, and each of them counts for itself, as before.

## A key that ends

The moment of the end stands in the record of the `put`, so it is written, checked and copied together with the value. Nothing happens on the disk when it comes. A write looks at the clock (`Disk::now`) when it begins, and that decides when its values end. The store also looks at the clock when it is opened, in `refresh`, `compact` and after a write, and takes what has ended out of its index then. In between, `get` and `keys` show the same moment, and that is why a `scan` never finds a key without its value. The index holds only the last write of each key, so an older value can't come back. `compact` writes what is in the index.

A record without an end looks as it did before there were ends. So the files change only for who uses them.

## How it is tested

| Where | What |
|---|---|
| `crates/minikv/tests/calls.rs`, `like_reference.rs` | the calls and the program, by example and against `crates/reference` |
| `simulated.rs`, `crates/testkit`, `dst` | kills, errors and losses of power at every call, and in long random stories |
| `damage.rs`, `fuzz/fuzz_targets/damage.rs` | every byte changed, every length, and several blows at once |
| `ends.rs`, `crates/minikv/tests/old` | keys that end, with a clock that the test moves and with the real one, and stores that the first version wrote, one of them killed |
| `batch.rs` | a batch that is killed, fails or loses its power at every call, wrong lines, and others who look at the same time |
| `tidy.rs` | the size of the files at every moment, trouble at every call of a write that tidies, no room, damage, and big stores of versions that didn't tidy |
| `commands.rs`, `trouble.rs`, `speed.rs` | the real program: what it prints, `kill -9`, ten at once, a full disk, a hundred thousand keys |
