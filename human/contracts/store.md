> **HUMAN PART, AI-SIMULATED.**

# Store

Page version 1. Part of the [contracts](CONTRACTS.md). Builds on nothing.

## 1. Goal

Keeps keys and values on the disk for somebody's own scripts. What was answered with `ok` is there, whatever happens to the program or the power. A damaged file is told, and never answered from.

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
    compact()
    refresh()
  }
  Store --> Disk : keeps its files on
  Store --> Change : carries out
  Store --> Error : can answer with
  class Change {
    <<one of>>
    Put
    Del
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
  }
```

**Store:** The keys and values in one folder, and the number of the last write.

| Part | What it is |
|---|---|
| `keys` | the keys, sorted by their bytes |
| `number` | the number of the last write |

**Change:** One write.

| One of | When |
|---|---|
| `Put` | Store this value under this key, in place of an older one. |
| `Del` | Take this key away. It may be missing already. |

**Error:** Why a call was refused.

| One of | When |
|---|---|
| `Limit` | A key or a value is too long, or a key is empty. Nothing changed. Exit code 2. |
| `Damaged` | A file isn't what was written. The text says which and what is wrong with it. Exit code 3. |
| `Io` | The disk or the system refused something. Exit code 3. |

**Disk:** One folder with files in it. The program uses a real one, and tests use one that fails or loses its power on purpose.

| Fixed number | Value | What for |
|---|---:|---|
| `MAX_KEY` | 1024 | The most bytes a key can have. The fewest is 1. |
| `MAX_VALUE` | 1,000,000 | The most bytes a value can have. The fewest is 0. |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Store.open` | a disk | the store, after every byte that counts was read and checked, and is safe on the disk. A folder without a store is an empty store. Changes no file | Damaged, Io | open the folder `shop`: a store with 2 keys and the number 5 |
| `Store.number` | nothing | the number of the last write, 0 in a new store | none | after the first `put`: 1 |
| `Store.get` | a key | the value, or nothing if there is no such key | Limit, Damaged, Io | get `milk`: `2` |
| `Store.keys` | nothing | all keys, sorted by their bytes | none | `bread`, then `milk` |
| `Store.write` | some changes, in their order | the number of the last one, once all of them are safe on the disk. If the power goes before that, the first ones may be there and the rest not, but none by halves | Limit, Damaged, Io | put `milk` `2`, then del `bread`, in a new store: 2 |
| `Store.compact` | nothing | the number of the last write, which stays as it is, once the smaller file is safe on the disk | Damaged, Io | after 1000 writes of the same key: 1000, and the file holds that key once |
| `Store.refresh` | nothing | nothing. The store has caught up with what another program wrote into the folder in the meantime | Damaged, Io | `load` waits for its next line, someone else puts `eggs`, `load` goes on: it knows `eggs` |
| `Disk.len` | a file name | how many bytes the file has, or nothing if there is no such file | what the system says | `minikv.data`: 8230 |
| `Disk.read` | a file name, a place in it, room for bytes | how many bytes it read into the room from that place on. 0 only at the end of the file or if there is no room | what the system says, also if there is no such file | `minikv.data`, from byte 0, room for 4096: 4096 |
| `Disk.write` | a file name, a place in it, bytes | nothing, once all bytes are written at that place. Makes the file if it isn't there, and makes it longer if needed | what the system says. Any part of the bytes may be written then | write 38 bytes at the end of `minikv.data` |
| `Disk.cut` | a file name, a length | nothing. The file ends after that many bytes now | what the system says | cut `minikv.data` to 8230 bytes |
| `Disk.sync` | a file name | nothing, once everything in this file is safe from a loss of power | what the system says. What was written before is safe then only if it is written again and the next `sync` goes well | sync `minikv.data` |
| `Disk.rename` | the old name, the new name | nothing. A file that had the new name is replaced in one step | what the system says | `minikv.new` becomes `minikv.data` |
| `Disk.remove` | a file name | nothing. The file is gone | what the system says, also if there is no such file | remove `minikv.new` |
| `Disk.sync_folder` | nothing | nothing, once the names of all files are safe from a loss of power: which there are, and which were renamed or removed | what the system says | after a rename |

| Say this | Answer | For example |
|---|---|---|
| `minikv <dir> put K V` | `ok N` once the write is safe on the disk. Exit code 0 | `minikv shop put milk 2` in a new store prints `ok 1` |
| `minikv <dir> del K` | `ok N`, also if the key was missing. Exit code 0 | `minikv shop del milk` prints `ok 2` |
| `minikv <dir> get K` | the value and a line break, exit code 0. Nothing and exit code 1 if there is no such key | `minikv shop get milk` prints `2` |
| `minikv <dir> scan` | for each key a line with the key, a tab and the value, sorted by the bytes of the keys. Exit code 0 | `bread`, tab, `3`, then `milk`, tab, `2` |
| `minikv <dir> compact` | `ok N` with the number of the last write. Exit code 0 | `minikv shop compact` after five writes prints `ok 5` |
| `minikv <dir> load` | for each line of stdin (`put K V`, `del K` or `compact`) `ok N`, before it waits for the next line. Exit code 0 | the lines `put milk 2` and `del bread` in a new store print `ok 1` and `ok 2` |

<!-- end of the generated part -->

## 3. Rules

* <a id="s1"></a>**S1 v1 Ok means safe.** A write that was answered with `ok N` is there from then on, also if the program is killed or the power goes right after it, until a later write changes the same key. The same holds for everything that `get` or `scan` has shown.
* <a id="s2"></a>**S2 v1 In order, and never by halves.** After a kill, a loss of power or an error, the store holds exactly what the first M writes left, for some M that is at least the last number answered with `ok`. A write that was cut short is there whole or not at all, and it is no damage: the next command simply works, without a message, and the next write gets the number M + 1. A `compact` that was cut short changes nothing that `get`, `scan` or the numbers show.
  *Depends on:* [S1 v1](#s1)
* <a id="s3"></a>**S3 v1 Every write has a number.** The first `put` or `del` in a new store is 1, and each further one is one more, also a `del` of a missing key and a `put` of the same value again. `compact` and a restart don't change the number.
* <a id="s4"></a>**S4 v1 The last write counts.** `get` prints the value of the last `put` of this key and a line break. If there was none, or a `del` came after it, it prints nothing and the exit code is 1. `scan` prints exactly the keys for which `get` finds a value, each once, sorted by their bytes. All bytes come back as they went in.
* <a id="s5"></a>**S5 v1 Load works line by line.** `load` carries out its lines in their order and prints `ok N` for each. It prints the answer to every line that it has received whole before it waits for more. At the first line that is wrong it stops with exit code 2: the lines before it are done and answered, that line and all after it are not carried out. Wrong is every line that isn't exactly `put K V`, `del K` or `compact`, also an empty one, `del a b`, and `compact` with something behind it. The last line counts also without a line feed at its end.
* <a id="s6"></a>**S6 v1 Compact keeps everything and makes it small.** After `compact`, `get`, `scan` and the number are the same as before. All files of the store together have at most 10,000 bytes, and for each key the bytes of the key, the bytes of its value and 32 more.
* <a id="s7"></a>**S7 v1 Typed wrong changes nothing.** An unknown command, a missing or extra argument, an empty name for the folder, an empty key, a key of more than 1024 bytes or a value of more than 1,000,000 bytes ends with exit code 2 and a message on stderr. Nothing is printed on stdout, and no folder or file is made or changed. For a wrong line of a `load`, [S5](#s5) says what happens.
* <a id="s8"></a>**S8 v1 Looking changes nothing.** `get` and `scan` make no folder and no file, and change none. In a folder that isn't there or has no store in it, `get` ends with 1 and `scan` prints nothing and ends with 0. If `<dir>` is a file and not a folder, that is trouble for every command: exit code 3, and the file stays as it is.
* <a id="s9"></a>**S9 v1 Several at once.** When several programs work on the same folder at the same time, the result is as if their commands, and the single lines of a `load`, had come one after the other. They wait for each other and don't fail because of it. A `load` that waits for its next line, and a `get`, `scan` or `load` that waits for somebody to read what it prints, hold up nobody.
* <a id="s10"></a>**S10 v1 A hundred thousand keys.** With 100,000 keys of up to 20 bytes and values of 100 bytes, `load` from a file writes them within 5 minutes, and each of `get`, `put`, `del`, `scan` and `compact` takes less than 5 seconds. This is measured with the release build on a computer with an SSD.
* <a id="s13"></a>**S13 v1 Nothing else is printed.** Stdout holds the answers of the table above and nothing else. When the exit code is 0 or 1, stderr stays empty. There are no colors, no version command and no help command: `--help` is typed wrong, like any other unknown word, and the message on stderr then says how to type it.

## 4. Constraints

* The folder holds two files: `minikv.data` with everything in it, and `minikv.txt`, which says in a sentence for people what this folder is. A third one, `minikv.new`, is there while `compact` runs, or is left over from one that was cut short. It never counts, and the next `compact` replaces it. Other files in the folder are left alone.
* A new store appears in one step: `minikv.data` is made whole under the name `minikv.new`, and gets its real name once it is safe. Then comes `minikv.txt`, and only when that is safe too, the first `ok`. So if `minikv.txt` is there and `minikv.data` is not, then `minikv.data` was lost, and that is damage. If only `minikv.txt` is missing, the next write makes it again.
* `minikv.data` starts with two pages of 4096 bytes. Each says the number of the last write, where the data ends, and a checksum. They are written in turn, so a loss of power can spoil only one of them. After them comes one record behind the other. The checksum of a record covers the record and everything before it.
* A write waits for the disk twice: first the record, then the page that says that it counts. That is how a write that was cut short can be told from a damaged one.
* Behind the end that the newest page names there can only be what a write left that was cut short. Records there that are whole and match everything before them count. The rest doesn't, and the next write replaces it.
* If one of the two pages is damaged, there has to be at least one such record behind the end that the other page names, and nothing else. Then the store is complete, because the record was safe before the page was touched. If there is none, it is damage.
* Every command makes what it found safe before it answers, the names of the files too. The first write of a command, and of a `load` after each wait, doesn't rely on that: it writes again whatever an earlier write may have left there without its `ok`, and only then adds its own.
* Every command reads and checks the whole file. All keys have to fit into memory, but not the values.
* `minikv.data` only grows until somebody says `compact`. That needs room for the new file beside the old one.
* The first `put`, `del`, `load` or `compact` also makes the folders above `<dir>` if they are missing. `load` makes the folder even if no line comes.
* A line for `load` ends with a line feed, and nothing else is taken off: a carriage return is part of the value. The last line may end without one. `put K` without a space behind K is wrong, `put K ` with nothing behind the space stores an empty value. An empty line is wrong.
* If an answer can't be written to stdout, because the reader has gone or a disk is full, the program stops with exit code 3. `load` carries out no further lines then. If stdout was closed before the start (`>&-`), nobody wants to see the answers: everything goes on as usual, with the usual exit codes.
* What a **Disk** promises, and all the store may rely on: after a loss of power, everything is there that was written before the last `sync` of that file that went well. Bytes that were written or cut off after it may be old, new or anything else, each on its own, and the file may have any length between. After a `sync` that failed, a later one doesn't make up for it: bytes from before the failure have to be written again. A new, renamed or removed name may be back to what it was at the last `sync_folder` that went well, but never names half of a file. A `sync_folder` that goes well makes all names safe, also after one that failed.
* After `Io` from `write`, `compact` or `refresh`, this `Store` refuses everything else but `get`, `keys` and `number`. A new `open` goes on.
* There is no flag to switch this off, because it is the first version and nothing exists yet that it could break. It is undone by not using it.
* The layout of `minikv.data` has a version in it. A later program can read these files, or says that it can't.

## 5. When things fail

* <a id="s11"></a>**S11 v1 Damage is told.** If bytes of the store's files were changed, or a file was cut short, emptied or removed, each command either does and prints exactly what it would have without the damage, or it prints nothing on stdout, says on stderr which file is damaged, ends with exit code 3 and changes no file. The first is only possible if the damaged place no longer counts for anything, or if the rest of the file makes up for it with certainty. If the program can't tell damage from a write that was cut short, it says damage. It never prints a wrong value, leaves out a key or a write that was answered with `ok`, or says that a key is missing when it isn't.
  *Depends on:* [S1 v1](#s1)
* <a id="s12"></a>**S12 v1 A disk that fails is told.** If the disk is full, refuses or breaks, the command ends with exit code 3 and a message on stderr, and prints no `ok` for a write that isn't safe. Everything that had its `ok` before is still there, and once the disk works again, so does the store. A `compact` that fails leaves the store as it was.
  *Depends on:* [S1 v1](#s1), [S2 v1](#s2)

## 6. Out of scope

* Repairing a damaged store, or reading what is left of it. That is what a copy of the folder is for.
* Noticing that somebody put an older copy of the files back, or removed all of them.
* A value that never got its `ok`, but was shown by `get` after its command was killed: it can still vanish if the disk then refuses a `sync` and after that the power goes. What got its `ok` can't.
* Keeping values secret, or safe from somebody who changes them and their checksums on purpose.
* Values with a line break or a tab in `scan`: they come out as they are, so a script can't always tell where one ends.
* Values with a line break and keys with a space in `load`.
