> **HUMAN PART, AI-SIMULATED.**

# Store

Page version 6. Part of the [contracts](CONTRACTS.md). Builds on nothing.

## 1. Goal

Keeps keys and values on the disk for somebody's own scripts. What was answered with `ok` is there, whatever happens to the program or the power. A damaged file is told, and never answered from. A value can be stored for some time only, and then it is gone by itself. Several changes can be made at once, all of them or none. A value can be replaced only if it is still the one that somebody expects. What was replaced or deleted doesn't fill the disk.

## 2. Models and calls

The commands are what a person types. The calls below them are for tests, which put a disk that fails on purpose in place of the real one.

<!-- made from store.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Store {
    the keys, sorted by their bytes
    the number of the last write
    open(a disk)
    number()
    get(a key)
    keys()
    write(some changes, in their order)
    write_timed(some writes, in their order)
    write_batch(some writes, in their order)
    swap(a key, the old value, the new value)
    compact()
    refresh()
  }
  Store --> Disk : keeps its files on
  Store --> Change : carries out
  Store --> Write : carries out
  Store --> Error : can answer with
  class Change {
    <<one of>>
    Put
    Del
  }
  class Write {
    <<one of>>
    Plain
    PutFor
  }
  class Error {
    <<one of>>
    Limit
    Damaged
    Io
  }
  class Disk {
    <<given from outside>>
    len(a file name)
    read(a file name, a place in it, room for bytes)
    write(a file name, a place in it, bytes)
    cut(a file name, a length)
    sync(a file name)
    rename(the old name, the new name)
    remove(a file name)
    sync_folder()
    now()
  }
```

**Store:** The keys and values in one folder, and the number of the last write.

| Part | What it is |
|---|---|
| `keys` | the keys, sorted by their bytes |
| `number` | the number of the last write |

**Change:** One write without a time.

| One of | When |
|---|---|
| `Put` | Store this value under this key, in place of an older one. |
| `Del` | Take this key away. It may be missing already. |

**Write:** One write, with a time or without.

| One of | When |
|---|---|
| `Plain` | A change without a time. What it puts stays for good. |
| `PutFor` | Store this value under this key, in place of an older one, for that many seconds. |

**Error:** Why a call was refused.

| One of | When |
|---|---|
| `Limit` | A key or a value is too long, a key is empty, or the seconds are 0 or too many. Nothing changed. Exit code 2. |
| `Damaged` | A file isn't what was written. The text says which and what is wrong with it. Exit code 3. |
| `Io` | The disk or the system refused something. Exit code 3. |

**Disk:** One folder with files in it, and the clock. The program uses a real one, and tests use one that fails or loses its power on purpose.

| Fixed number | Value | What for |
|---|---:|---|
| `MAX_KEY` | 1024 | The most bytes a key can have. The fewest is 1. |
| `MAX_VALUE` | 1,000,000 | The most bytes a value can have. The fewest is 0. |
| `MAX_SECONDS` | 1,000,000,000 | The most seconds that a value can be given. The fewest is 1. |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Store.open` | a disk | the store, after every byte that counts was read and checked, and is safe on the disk. A folder without a store is an empty store. Changes no file. It looks at the clock once, and keys that have ended by then are not in it | Damaged, Io | open the folder `shop`: a store with 2 keys and the number 5 |
| `Store.number` | nothing | the number of the last write, 0 in a new store | none | after the first `put`: 1 |
| `Store.get` | a key | the value, or nothing if there is no such key. It goes by the moment at which this store last looked at the clock: in `open`, `refresh`, `compact`, `swap` or a write | Limit, Damaged, Io | get `milk`: `2` |
| `Store.keys` | nothing | all keys for which `get` finds a value, sorted by their bytes | none | `bread`, then `milk` |
| `Store.write` | some changes, in their order | the number of the last one, once all of them are safe on the disk. If the power goes before that, the first ones may be there and the rest not, but none by halves. If the file would get too big by that, a new and small one takes its place, and it is no error if only that fails | Limit, Damaged, Io | put `milk` `2`, then del `bread`, in a new store: 2 |
| `Store.write_timed` | some writes, in their order | the same as `write`. The time of each value begins at the moment of this call | Limit, Damaged, Io | put `session` `anna` for 1800 seconds, then del `bread`, in a new store: 2 |
| `Store.write_batch` | some writes, in their order | the same as `write_timed`, but if the power goes before that, or something fails, all of them are there or none. With no writes it is the number of the last write, and nothing changes | Limit, Damaged, Io | del `old:7`, then put `new:7` `anna`, in a store with the number 5: 7 |
| `Store.swap` | a key, the old value, the new value | the number of this write, once the new value is safe on the disk. Nothing if the key has another value or none at the moment of this call, and then nothing changes. In both cases it looks at the clock. Like the other calls it goes by what this store knows: what another program wrote counts after a `refresh` | Limit, Damaged, Io | `seat` is `free` in a store with the number 1. swap `seat` `free` `anna`: 2. The same with `bob` after that: nothing |
| `Store.compact` | nothing | the number of the last write, which stays as it is, once the smaller file is safe on the disk. Keys that have ended are not in it | Damaged, Io | after 1000 writes of the same key: 1000, and the file holds that key once |
| `Store.refresh` | nothing | nothing. The store has caught up with the clock, and with what another program wrote into the folder in the meantime | Damaged, Io | `load` waits for its next line, someone else puts `eggs`, `load` goes on: it knows `eggs` |
| `Disk.len` | a file name | how many bytes the file has, or nothing if there is no such file | what the system says | `minikv.data`: 8230 |
| `Disk.read` | a file name, a place in it, room for bytes | how many bytes it read into the room from that place on. 0 only at the end of the file or if there is no room | what the system says, also if there is no such file | `minikv.data`, from byte 0, room for 4096: 4096 |
| `Disk.write` | a file name, a place in it, bytes | nothing, once all bytes are written at that place. Makes the file if it isn't there, and makes it longer if needed | what the system says. Any part of the bytes may be written then | write 38 bytes at the end of `minikv.data` |
| `Disk.cut` | a file name, a length | nothing. The file ends after that many bytes now | what the system says | cut `minikv.data` to 8230 bytes |
| `Disk.sync` | a file name | nothing, once everything in this file is safe from a loss of power | what the system says. What was written before is safe then only if it is written again and the next `sync` goes well | sync `minikv.data` |
| `Disk.rename` | the old name, the new name | nothing. A file that had the new name is replaced in one step | what the system says | `minikv.new` becomes `minikv.data` |
| `Disk.remove` | a file name | nothing. The file is gone | what the system says, also if there is no such file | remove `minikv.new` |
| `Disk.sync_folder` | nothing | nothing, once the names of all files are safe from a loss of power: which there are, and which were renamed or removed | what the system says | after a rename |
| `Disk.now` | nothing | what the clock says: milliseconds since the start of 1970. A **Disk** that doesn't say anything about it has the clock of the computer | none | on 2027-01-01 at 00:00 UTC: 1798761600000 |

| Say this | Answer | For example |
|---|---|---|
| `minikv <dir> put K V` | `ok N` once the write is safe on the disk. Exit code 0 | `minikv shop put milk 2` in a new store prints `ok 1` |
| `minikv <dir> put K V ttl SECONDS` | `ok N` like the one above. The key is gone by itself that many seconds later. Exit code 0 | `minikv shop put session anna ttl 1800` prints `ok 3`, and half an hour later `get session` prints nothing |
| `minikv <dir> swap K OLD NEW` | `ok N` once the value NEW is safe on the disk, if the value of K was OLD. Exit code 0. Otherwise `no`, exit code 1, and nothing has changed | `minikv shop swap seat free anna` prints `ok 2` if `seat` is `free`, and `minikv shop swap seat free bob` after that prints `no` |
| `minikv <dir> del K` | `ok N`, also if the key was missing. Exit code 0 | `minikv shop del milk` prints `ok 2` |
| `minikv <dir> get K` | the value and a line break, exit code 0. Nothing and exit code 1 if there is no such key | `minikv shop get milk` prints `2` |
| `minikv <dir> scan` | for each key a line with the key, a tab and the value, sorted by the bytes of the keys. Exit code 0 | `bread`, tab, `3`, then `milk`, tab, `2` |
| `minikv <dir> compact` | `ok N` with the number of the last write. Exit code 0 | `minikv shop compact` after five writes prints `ok 5` |
| `minikv <dir> load` | for each line of stdin (`put K V`, `put K V ttl SECONDS`, `del K` or `compact`) `ok N`, before it waits for the next line. Exit code 0 | the lines `put milk 2` and `del bread` in a new store print `ok 1` and `ok 2` |
| `minikv <dir> batch` | one line `ok N`, once all lines of stdin (`put K V`, `put K V ttl SECONDS` or `del K`) are safe on the disk together. N is the number of the last one. Exit code 0. Nothing, and exit code 2, if one line is wrong | the lines `del old:7` and `put new:7 anna` in a store with the number 5 print `ok 7` |

<!-- end of the generated part -->

## 3. Rules

* <a id="s1"></a>**S1 v2 Ok means safe.** A write that was answered with `ok N` is there from then on, also if the program is killed or the power goes right after it, until a later write changes the same key or its time is over ([S14](#s14)). The time that a value was given is as safe as the value. The same holds for everything that `get` or `scan` has shown.
* <a id="s2"></a>**S2 v1 In order, and never by halves.** After a kill, a loss of power or an error, the store holds exactly what the first M writes left, for some M that is at least the last number answered with `ok`. A write that was cut short is there whole or not at all, and it is no damage: the next command simply works, without a message, and the next write gets the number M + 1. A `compact` that was cut short changes nothing that `get`, `scan` or the numbers show.
  *Depends on:* [S1 v2](#s1)
* <a id="s3"></a>**S3 v1 Every write has a number.** The first `put` or `del` in a new store is 1, and each further one is one more, also a `del` of a missing key and a `put` of the same value again. `compact` and a restart don't change the number.
* <a id="s4"></a>**S4 v2 The last write counts.** `get` prints the value of the last `put` of this key and a line break. If there was none, or a `del` came after it, or its time is over ([S14](#s14)), it prints nothing and the exit code is 1. `scan` prints exactly the keys for which `get` finds a value, each once, sorted by their bytes. All bytes come back as they went in.
* <a id="s5"></a>**S5 v2 Load works line by line.** `load` carries out its lines in their order and prints `ok N` for each. It prints the answer to every line that it has received whole before it waits for more. At the first line that is wrong it stops with exit code 2: the lines before it are done and answered, that line and all after it are not carried out. Wrong is every line that isn't exactly `put K V`, `put K V ttl SECONDS`, `del K` or `compact`, also an empty one, `del a b`, and `compact` with something behind it. If what stands behind `put K ` ends with a space, `ttl`, a space and only digits, then the digits are the SECONDS and V is what stands before that space, also if V is empty then. Such a line is wrong if the SECONDS aren't allowed ([S7](#s7)). Every other `put` is one without a time, and V is everything behind `put K `, as before: `put a 1 ttl 5s` stores `1 ttl 5s`, and `put a ttl 5` stores `ttl 5`. The last line counts also without a line feed at its end.
* <a id="s6"></a>**S6 v1 Compact keeps everything and makes it small.** After `compact`, `get`, `scan` and the number are the same as before. All files of the store together have at most 10,000 bytes, and for each key the bytes of the key, the bytes of its value and 32 more.
* <a id="s7"></a>**S7 v2 Typed wrong changes nothing.** An unknown command, a missing or extra argument, an empty name for the folder, an empty key, a key of more than 1024 bytes, a value of more than 1,000,000 bytes, another word where `ttl` belongs or SECONDS that aren't allowed ends with exit code 2 and a message on stderr. Nothing is printed on stdout, and no folder or file is made or changed. SECONDS are digits and nothing else, and as a number 1 to 1,000,000,000. Zeros in front change nothing, however many there are: `060` is 60. For a wrong line of a `load`, [S5](#s5) says what happens.
* <a id="s8"></a>**S8 v1 Looking changes nothing.** `get` and `scan` make no folder and no file, and change none. In a folder that isn't there or has no store in it, `get` ends with 1 and `scan` prints nothing and ends with 0. If `<dir>` is a file and not a folder, that is trouble for every command: exit code 3, and the file stays as it is.
* <a id="s9"></a>**S9 v1 Several at once.** When several programs work on the same folder at the same time, the result is as if their commands, and the single lines of a `load`, had come one after the other. They wait for each other and don't fail because of it. A `load` that waits for its next line, and a `get`, `scan` or `load` that waits for somebody to read what it prints, hold up nobody.
* <a id="s10"></a>**S10 v1 A hundred thousand keys.** With 100,000 keys of up to 20 bytes and values of 100 bytes, `load` from a file writes them within 5 minutes, and each of `get`, `put`, `del`, `scan` and `compact` takes less than 5 seconds. This is measured with the release build on a computer with an SSD.
* <a id="s18"></a>**S18 v1 The files stay small by themselves.** After each `ok` of a `put`, `del`, `load` or `batch` that writes something, all files of the store together have at most 2,000,000 bytes and twice as many as they would have right after a `compact`, unless the tidying failed ([S19](#s19)). The same holds for a store that was bigger before, and it doesn't matter how many commands were killed since then. While a command works, there can be in addition one more file as big as after a `compact`. So as long as a store has at most 1,000,000 bytes after a `compact`, however often they are overwritten, there are never more than 10,000,000 bytes in the folder.
  *Depends on:* [S6 v1](#s6)
* <a id="s19"></a>**S19 v1 Nobody notices the tidying.** A command that makes the files small by itself prints what it would have printed without that, with the same exit code and the same numbers, and `get` and `scan` print the same afterwards. If it is killed, if the power goes or if the disk fails while it tidies, nothing of what is in the store is lost. If only the tidying fails, for example because there is no room for another file, the write is carried out without it, with `ok` and exit code 0. The next command that writes tries again, and the same `load` after 2,000,000 more bytes. Damage is told all the same: if a command finds a damaged place while it tidies, its write isn't carried out, it ends with exit code 3 as [S11](#s11) says, and the files are as they were. `get` and `scan` never tidy.
  *Depends on:* [S1 v2](#s1), [S2 v1](#s2), [S3 v1](#s3), [S8 v1](#s8), [S11 v1](#s11)
* <a id="s13"></a>**S13 v1 Nothing else is printed.** Stdout holds the answers of the table above and nothing else. When the exit code is 0 or 1, stderr stays empty. There are no colors, no version command and no help command: `--help` is typed wrong, like any other unknown word, and the message on stderr then says how to type it.
* <a id="s14"></a>**S14 v1 A key can end by itself.** After `put K V ttl SECONDS` the key is there until that many seconds have passed since the write was carried out, and from then on it is gone for every command, as if somebody had said `del K` at that moment: `get` doesn't find it, `scan` leaves it out, and an older value under the same key doesn't come back. The clock of the computer counts, also while no program runs or the computer is off. That a key ends is no write: the number stays as it is. Only the last write of a key says when it ends. So a `put` without `ttl` stays for good, and one with `ttl` starts anew. `get`, `scan`, `compact` and a restart don't make the time longer or shorter. Keys without a time are never touched by any of this. A key that has ended takes no room any more after the next `compact`.
  *Depends on:* [S4 v2](#s4)
* <a id="s15"></a>**S15 v3 What was stored before stays.** A store that an earlier version has written reads the same as it did there, also if that version was killed in the middle of a write. None of its keys ends by itself unless it was put with `ttl`, and every command works on it. As long as nobody used `ttl` or a `batch` with more than one line, the files are ones that the first version could have written too, so that every version can go on with them.
* <a id="s16"></a>**S16 v1 A batch is all or nothing.** Every line of a `batch` is a write with a number of its own, in the order of the lines, and `ok N` has the number of the last one. After an `ok` all of them are there. After a kill, a loss of power, a disk that fails or any other trouble, either all of them are there or none, and the same holds for what any other command finds while a `batch` is carried out: each command, and each line of a `load`, goes by a moment before all of the lines or after all of them. If none are there, the numbers go on as if there had been no `batch`.
  *Depends on:* [S1 v2](#s1), [S2 v1](#s2), [S3 v1](#s3)
* <a id="s17"></a>**S17 v1 A batch begins when it is known in full.** `batch` reads its lines from stdin and carries out nothing before stdin has ended. Until then it holds up nobody, and makes no folder and no file. A line is `put K V`, `put K V ttl SECONDS` or `del K`, exactly as in a `load` ([S5](#s5)), and the last one counts also without a line feed at its end. If one line is anything else, also `compact` or an empty line, nothing is carried out or made, the exit code is 2, and the message on stderr has the number of the first wrong line, counted from 1. Up to 1,000 lines with 1,000,000 bytes in all always work. More than 100,000 lines, or more than 100,000,000 bytes, are refused with exit code 2 like a wrong line. If stdin can't be read to its end, the exit code is 3 and nothing is carried out. Without any line it prints `ok N` with the number of the last write and changes no key and no number.
  *Depends on:* [S5 v2](#s5)
* <a id="s20"></a>**S20 v1 Only if nobody was faster.** `swap K OLD NEW` looks and writes in one step that nobody else gets between. If the value of K is OLD then, byte by byte, it prints `ok N` with exit code 0, and it is a `put K NEW` without a time. So everything that the other rules say of such a `put` holds for it: it is safe, it has the next number, it ends a time that the old value had, and the files stay small. That is so also if NEW is the same as OLD. If K has another value, or there is no such key, or its time is over, it prints `no` with exit code 1, and no file, no folder and no number has changed, as after a `get`. In a folder that isn't there or has no store in it the answer is `no`, too. So if many ask for a `swap` of the same key from the same OLD at the same time, and nobody stores OLD there again (a `swap` to OLD itself does that), only one of them hears `ok`. OLD and NEW have the limits of a value, and what [S7](#s7) says about them holds for both. `load` and `batch` know no `swap`: such a line is wrong there.
  *Depends on:* [S1 v2](#s1), [S2 v1](#s2), [S3 v1](#s3), [S4 v2](#s4), [S7 v2](#s7), [S8 v1](#s8), [S9 v1](#s9), [S14 v1](#s14)

## 4. Constraints

* The folder holds two files: `minikv.data` with everything in it, and `minikv.txt`, which says in a sentence for people what this folder is. A third one, `minikv.new`, is there while `compact` runs or another command tidies, or is left over from one that was cut short. It never counts, and the next command that writes something takes it away. Other files in the folder are left alone.
* All of this is about a folder that doesn't belong to a node. If there is a file `minikv.node` in it, it does, and [Nodes](nodes.md#n9) says what the commands do there.
* A new store appears in one step: `minikv.data` is made whole under the name `minikv.new`, and gets its real name once it is safe. Then comes `minikv.txt`, and only when that is safe too, the first `ok`. So if `minikv.txt` is there and `minikv.data` is not, then `minikv.data` was lost, and that is damage. If only `minikv.txt` is missing, the next write makes it again.
* `minikv.data` starts with two pages of 4096 bytes. Each says the number of the last write, where the data ends, and a checksum. They are written in turn, so a loss of power can spoil only one of them. After them comes one record behind the other. The checksum of a record covers the record and everything before it.
* A `swap` that says `ok` leaves the same record as a `put`, so nothing in the layout is new, and every version since the first can go on with the files.
* If a `swap` is killed or ends with exit code 3, its write may be there or not, as with a `put`. Then `get` shows it. Whoever says the same `swap` again hears `no` if the first one was carried out.
* A `swap` takes no longer than [S10](#s10) allows for a `put`.
* A write waits for the disk twice: first the record, then the page that says that it counts. That is how a write that was cut short can be told from a damaged one.
* Behind the end that the newest page names there can only be what a write left that was cut short. Records there that are whole and match everything before them count, but those of a `batch` only if all of them are there. The rest doesn't count, and the next write replaces it.
* If one of the two pages is damaged, there has to be at least one such record behind the end that the other page names, and nothing else. Then the store is complete, because the record was safe before the page was touched. If there is none, it is damage.
* Every command makes what it found safe before it answers, the names of the files too. The first write of a command, and of a `load` after each wait, doesn't rely on that: it writes again whatever an earlier write may have left there without its `ok`, and only then adds its own.
* Every command reads and checks the whole file. All keys have to fit into memory, but not the values.
* One command, and one line of a `load`, goes by one moment. It is taken once the command has its turn and has read the file, so waiting for others uses up no time of the value. A `scan` whose answer is read slowly still shows what was there at that moment. Lines of a `load` that came together may go by the same moment, and all lines of a `batch` do: their times begin once stdin has ended and it is their turn.
* What is stored is the moment of the end, in milliseconds since the start of 1970, and not how long it takes until then. If somebody sets the clock of the computer forward, keys end earlier. If somebody sets it back, they end later, and one that was gone can be there again until its time comes once more. If somebody says `compact` while the clock is wrong, what is gone by that clock is gone for good. More is not promised for a clock that is wrong or was changed. But an older value never comes back, and a key without a time is never touched.
* A write is added at the end of `minikv.data`. If the file would get too big by that ([S18](#s18)), the command makes a new file instead, as `compact` does, with everything that is there after the write. So a store never grows because of commands that are killed while they tidy. When a command has ended, nothing goes on. A key that has ended still takes its room until then, and since only writes tidy, a store that nobody writes to stays as big as it is. `compact` is still there and makes the files as small as they can be.
* Tidying needs room for the new file beside the old one, and takes about as long as a `compact`. Before it comes again, about as many bytes have to be written, replaced or deleted as the new file has, and 2,000,000 more. [S10](#s10) holds for a command that tidies too. With a much bigger store such a write takes a second or two, and with a very big one it may be more. Other programs wait for it as for every write.
* The first `put`, `del`, `load` or `compact` also makes the folders above `<dir>` if they are missing, and so does the first `batch` that has no wrong line. `load` makes the folder even if no line comes. Whether a `batch` without any line makes it is left open.
* A line for `load` ends with a line feed, and nothing else is taken off: a carriage return is part of the value. The last line may end without one. `put K` without a space behind K is wrong, `put K ` with nothing behind the space stores an empty value. An empty line is wrong.
* If an answer can't be written to stdout, because the reader has gone or a disk is full, the program stops with exit code 3. `load` carries out no further lines then. A `batch` whose `ok` can't be written has been carried out. If a `batch` has a wrong line and there is trouble with the store as well, the exit code may be 2 or 3. If stdout was closed before the start (`>&-`), nobody wants to see the answers: everything goes on as usual, with the usual exit codes.
* What a **Disk** promises, and all the store may rely on: after a loss of power, everything is there that was written before the last `sync` of that file that went well. Bytes that were written or cut off after it may be old, new or anything else, each on its own, and the file may have any length between. After a `sync` that failed, a later one doesn't make up for it: bytes from before the failure have to be written again. A new, renamed or removed name may be back to what it was at the last `sync_folder` that went well, but never names half of a file. A `sync_folder` that goes well makes all names safe, also after one that failed.
* After `Io` from `write`, `write_timed`, `write_batch`, `swap`, `compact` or `refresh`, this `Store` refuses everything else but `get`, `keys` and `number`. A new `open` goes on.
* There is no flag to switch this off. The files get small by themselves from now on, because the user asked for just that, and every version since the first can go on with a tidied file as [S15](#s15) says. For `batch` and `swap` the command is the switch: who doesn't use it gets the same answers as before. The store was the first version, and nothing existed that it could break. For keys that end, the word `ttl` is the switch: who doesn't use it gets the same answers as before, but for lines of a `load` whose value ends with ` ttl ` and digits.
* The layout of `minikv.data` has a version in it. A later program can read these files, or says that it can't.
* A `put` with `ttl` is a new kind of record, and all else in the layout stays. The first version doesn't know that kind: it says that the file is damaged, with exit code 3, and changes nothing. Only a first such `put` that was cut short before its `ok` can go unnoticed there, and is dropped then by the next write of that version. After all such keys have ended or were replaced or deleted, a `compact` by this version makes a file that the first one reads again.
* The records of a `batch` say that they belong together, all but the last one. The versions without `batch` don't know such records: they say that the file is damaged, with exit code 3, and change nothing. A `batch` that was cut short before its `ok` can go unnoticed there, but is never there by halves. After a `compact` by this version nothing of that is left in the file. A `batch` with one line leaves the same as a single `put` or `del`.

## 5. When things fail

* <a id="s11"></a>**S11 v1 Damage is told.** If bytes of the store's files were changed, or a file was cut short, emptied or removed, each command either does and prints exactly what it would have without the damage, or it prints nothing on stdout, says on stderr which file is damaged, ends with exit code 3 and changes no file. The first is only possible if the damaged place no longer counts for anything, or if the rest of the file makes up for it with certainty. If the program can't tell damage from a write that was cut short, it says damage. It never prints a wrong value, leaves out a key or a write that was answered with `ok`, or says that a key is missing when it isn't.
  *Depends on:* [S1 v2](#s1)
* <a id="s12"></a>**S12 v2 A disk that fails is told.** If the disk is full, refuses or breaks, the command ends with exit code 3 and a message on stderr, and prints no `ok` for a write that isn't safe. Everything that had its `ok` before is still there, and once the disk works again, so does the store. A `compact` that fails leaves the store as it was. The one exception is the tidying that a command does by itself: if that fails, [S19](#s19) says what happens.
  *Depends on:* [S1 v2](#s1), [S2 v1](#s2)

## 6. Out of scope

* Repairing a damaged store, or reading what is left of it. That is what a copy of the folder is for.
* Noticing that somebody put an older copy of the files back, or removed all of them.
* A value that never got its `ok`, but was shown by `get` after its command was killed: it can still vanish if the disk then refuses a `sync` and after that the power goes. What got its `ok` can't.
* Keeping values secret, or safe from somebody who changes them and their checksums on purpose.
* Values with a line break or a tab in `scan`: they come out as they are, so a script can't always tell where one ends.
* Values with a line break and keys with a space in `load`. A value that ends with a space, `ttl`, a space and digits, and stays for good: a `load` can't store it, the command can.
* Showing when a key ends, or changing that without a new `put`. `scan` shows nothing of it, so a store that is loaded from the `scan` of another one has lost all times.
* Telling whether the clock of the computer is right.
* Getting back what was replaced or deleted. It was in the file until the next `compact`, though nothing showed it. Now it can be gone after any write.
* Two commands that see the same moment. Between a `get` of one key and a `get` of another one, somebody's `batch` can be carried out. A single `scan` shows all of a `batch` or nothing of it.
* A `swap` that notices that the value was another one in the meantime and is OLD again. It goes only by the value that is there at its moment.
* A `swap` that makes a key which isn't there, gives a time, or says which value it found.
* Noticing that the program that writes the lines of a `batch` stopped too early. Where stdin ends, the `batch` ends.
