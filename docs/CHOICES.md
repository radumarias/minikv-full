# Choices the agents made

What a contract left open and an agent decided on its own, with the reason. A person can overrule each of them.

| Where | Choice | Reason |
|---|---|---|
| `store.rs`, `write_copy` | When a cut-off write left whole records behind, the next write copies the file and so needs room for a second one | They may have been shown by `get`, so they must not be written again in their place. It is rare: the program has to be stopped between two waits for the disk |
| `layout.rs`, the last record of a write is marked | With a damaged page, the records behind the end count only if the last one has the mark. That is a little stricter than the contract asks | Without it, a damaged page together with a file that was cut between two records would lose a write that had its `ok` without a word |
| `layout.rs`, a page knows which of the two it is | A page that was copied over the other one counts as damaged | Otherwise an old page in the place of the newest would take back a write without a word |
| `checksum.rs` | CRC-64/XZ, going on from record to record | It finds what a disk does to bytes. It is no protection against somebody who changes a file on purpose, and the contract doesn't ask for that |
| `commands.rs` | A message about wrong lines names the number of the line | So the user finds it in a long file |
| Tests | No `loom`, no valgrind | The program has one thread and no `unsafe` |
| `scripts/miri-tests.txt` | Only `small.rs` runs under Miri | The other ones take many minutes there, and there is no `unsafe` that they could find something in |
| `folder.rs`, `lock` | Those who only look at a store wait for each other too | If they could look together, somebody who wants to write might never get a turn. Each needs the folder only until the file is checked, and not while it prints |
| `folder.rs`, `make_names_safe` | Every command syncs the names of all folders above. If one can't be read, the command stops with exit code 3, unless only its owner can make something there and may read it, so that it isn't ours | An `ok` would be worth nothing if the folder itself could vanish. The exception is for places like `/home` that are closed to most users |
