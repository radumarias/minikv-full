> **HUMAN PART, AI-SIMULATED.**

# Nodes

Page version 6. Part of the [contracts](CONTRACTS.md). Builds on the [store](store.md).

## 1. Goal

Several computers, each with a folder of its own, hold the same keys and values. As long as more than half of them run and reach each other, somebody's scripts can write and read. What was answered with `ok` isn't lost when a computer breaks, and nobody is ever told something older than what somebody was told before. A value can be stored for some time only, and then it is gone for everybody.

A **node** is the program with `node` on one of the computers. The **group** is all nodes in the list. **More than half** always means more than half of the whole list: 2 of 3, 3 of 4, 3 of 5. A **client** is a program that connects to a node and sends lines.

## 2. Models and calls

The commands are what a person types and what a client sends. The calls below them are for tests, which put a network that loses messages, a clock of their own and a disk that fails on purpose around several nodes in one program.

<!-- made from nodes.toml by scripts/contracts.py, don't edit -->

```mermaid
classDiagram
  class Node {
    the writes of the group, in their order, as far as this node has them
    what it promised to the others
    open(a disk, the ID of the node, how many nodes the group has, any number, from which everything comes that has to look random)
    line(a number for this line, the line of a client, without its line break)
    message(the ID of another node, bytes that this one gave back for Send)
    work(the time in milliseconds, from any start on, which never goes back)
  }
  Node --> Out : gives back
  Node --> Disk : keeps its files on
  class Out {
    <<one of>>
    Send
    Answer
  }
```

**Node:** One node of a group, without its network and its clock. Whoever holds it brings it what came, and sends what it gives back.

| Part | What it is |
|---|---|
| `writes` | the writes of the group, in their order, as far as this node has them |
| `state` | what it promised to the others |

**Out:** Something that has to go out now.

| One of | When |
|---|---|
| `Send` | These bytes go to the node with this ID. They may get lost, come late, twice or in another order. |
| `Answer` | The answer to the line that was handed in with this number, without a line break. |

| Fixed number | Value | What for |
|---|---:|---|
| `MAX_NODES` | 7 | The most nodes that a group can have. The fewest is 1. |

| Call | Takes | Returns | Errors | For example |
|---|---|---|---|---|
| `Node.open` | a disk, the ID of the node, how many nodes the group has, any number, from which everything comes that has to look random | the node as its files say. An empty folder is a new node. The **Disk** is one that belongs to this node alone. Its clock says when keys end | Damaged, Io | open an empty folder as node 0 of 3: a node that knows nothing yet |
| `Node.line` | a number for this line, the line of a client, without its line break | nothing. A later `work` gives back exactly one answer with this number, unless the node ends before. Lines are carried out in the order in which they are handed in | none | number 17, `put milk 2` |
| `Node.message` | the ID of another node, bytes that this one gave back for `Send` | nothing. Bytes that no node could have sent change nothing | none | what node 1 sent to node 0 |
| `Node.work` | the time in milliseconds, from any start on, which never goes back | all that has to go out, once everything that it promises is safe on the disk. It wants to be called soon after each `line` and `message`, and every 50 milliseconds anyway. This time is only for how long something takes. For keys that end it looks at the clock of the **Disk** | Damaged, Io. The node has to end then | after `put milk 2` a message for each of the others, and once one of two has said that it has it: the answer 17, `ok 1` |

| Say this | Answer | For example |
|---|---|---|
| `minikv <dir> node ID ADDR,ADDR,...` | Runs the node with this place in the list, counted from 0, until somebody stops it. Prints nothing on stdout. Exit code 2 if it is typed wrong, 3 if there is trouble | `minikv shop node 0 pc1:7000,pc2:7000,pc3:7000` on pc1, the same with `node 1` on pc2 and `node 2` on pc3 |
| `put K V` | as a line to a node: `ok N` once the write is safe on the disks of more than half of the nodes, or `retry` | `put milk 2` in a new group: `ok 1` |
| `put K V ttl SECONDS` | as a line to a node: `ok N` like the one above, or `retry`. The key is gone by itself that many seconds later | `put lock anna ttl 30`: `ok 1`. After 40 seconds `get lock` is `none` on every node that can answer |
| `del K` | as a line to a node: `ok N` in the same way, also if the key was missing, or `retry` | `del milk`: `ok 2` |
| `swap K OLD NEW` | as a line to a node: `ok N` in the same way, if the value of K was OLD, `no` if it was another one or there was no such key, or `retry` | `swap seat free anna` when `seat` is `free`: `ok 2`. After that `swap seat free bob`: `no` |
| `get K` | as a line to a node: `value V`, or `none` if there is no such key, or `retry` | `get milk`: `value 2` |
| `any other line` | `error`, a space and what is wrong | `put milk`: `error there is no space behind the key` |

<!-- end of the generated part -->

## 3. Rules

* <a id="n1"></a>**N1 v2 Ok means safe on more than half.** A `put` or `del` that a node answered with `ok N` is safe on the disks of more than half of the nodes. It is there from then on for everybody, until a later write changes the same key or its time is over ([N14](#n14)), whatever happens to fewer than half of the nodes, and also if all of them are killed or lose their power at once and come back. N goes up with each write of the group, and it may skip numbers. There is one exception, for a folder that was lost while other nodes weren't there: [N7](#n7) says which.
* <a id="n2"></a>**N2 v1 One order for everybody.** All answers of all nodes fit one order of the writes, and each `put`, `del` and `get` has its place in it between the moment when it was sent and its answer. So once a write was answered with `ok`, or a `get` has shown it, no `get` that is sent later gives something older, on any node. This also holds for a node that was stopped or cut off for a while and doesn't know yet what the others did in the meantime.
  *Depends on:* [N1 v2](#n1)
* <a id="n3"></a>**N3 v2 Retry says that it isn't sure.** A node answers `retry` if it can't say `ok`, `value` or `none` now: because another node has to answer at the moment, too few of the others are there, or it takes too long. Once all lines before it on the same connection are answered, a line gets its answer within 5 seconds, with `retry` at the latest. A `get` with `retry` has changed no value. If the time of the key was over by the clock of this node, it may have made the end of the key count for everybody ([N14](#n14)). A `put` or `del` with `retry` was carried out once or not at all. Which of the two is settled before anything that is sent after this `retry` gets another answer than `retry`: so a `get` that comes later and is answered shows whether it happened, and that doesn't change any more. If the connection breaks before the answer, the write was carried out once, or not at all, or is carried out soon.
  *Depends on:* [N2 v1](#n2)
* <a id="n4"></a>**N4 v3 One answer for each line.** Each line that ends with a line feed gets exactly one line back, in the order of the lines, and the lines of one connection are carried out one after the other, also if many come at once without waiting. `put K V`, `put K V ttl SECONDS` and `del K` are written as in a `load` ([S5](store.md#s5)), with the same limits, `get K` is written like `del K`, `swap K OLD NEW` as [N13](#n13) says, and a carriage return belongs to V. All bytes come back as they went in. Every other line gets an answer that begins with `error`: an empty one, `compact`, `scan`, one with SECONDS that aren't allowed (`put a 1 ttl 0`), one with an empty key or one that is too long. Nothing is stored then, and the connection goes on. A last line without a line feed isn't carried out, because nobody knows whether it was whole. If the client only stops sending, it still gets all answers before the node closes the connection.
* <a id="n5"></a>**N5 v2 It goes on with more than half.** While more than half of the nodes run and reach each other, a client that asks all nodes in turn, again and again, gets another answer than `retry` within 10 seconds. How long it waits for a computer that doesn't answer at all doesn't count, and neither does more than one second between its questions. The same holds right after any node was stopped, killed or cut off, after nodes came back, and when a group starts for the first time, even if some of the nodes have never been started. A node that starts reads its files first, so this is promised as long as they have at most 1,000,000,000 bytes and at most 5,000,000 writes in them, and with more it may take longer. With half of the nodes or fewer, every answer is `retry` or `error`.
* <a id="n6"></a>**N6 v1 Who comes back catches up.** A node that was stopped or killed, lost its power or was cut off goes on with its folder and gets by itself what it missed. Nobody has to do anything, and the others go on in the meantime. It counts for the "more than half" of [N5](#n5) as soon as it reaches the others, and holds everything soon after.
  *Depends on:* [N1 v2](#n1)
* <a id="n7"></a>**N7 v1 A folder that was lost.** A node whose folder was lost can be started again with an empty or missing one, with the same ID and list. While all others are there, it gets everything back from them by itself, and nothing that was answered is lost or answered differently, also if another node breaks after it has caught up. If not all of them are there, and one that is there has met this node before, then it could be the only one that knew a write. So it waits until all others have answered it, does not count for the "more than half" until then, and answers `retry`. It waits as well if so many have lost their folders at the same time that they are more than half of the nodes. While it waits, it says on stderr for which nodes.
  The exception: if none of the nodes that are there has ever met this one, or heard of it from another, the node counts as new, because a group can start before all of its nodes were there once. If its folder was lost all the same, and those that knew it aren't there, then writes that were answered with `ok` can be missing in what the group does from then on. But they don't vanish without a word: a node that comes back and finds that the others have another history than its own ends with exit code 3 and a message, and its files stay as they are.
  *Depends on:* [N1 v2](#n1), [N2 v1](#n2)
* <a id="n8"></a>**N8 v1 A client harms nobody.** At least 50 clients can be connected to one node at the same time, and all of them get their answers. Whatever a client sends, however long a line is, however fast it sends, and also if it reads no answers, stops in the middle of a line or goes away: the node goes on, and the other clients get their answers within the times of these rules. A node has at most 500 connections with clients. If one more comes, it closes the one that has been quiet for the longest time, but never one that was quiet for less than 10 seconds or that waits for an answer. If there is none, it closes the new one. The other nodes always get in.
* <a id="n9"></a>**N9 v5 The folder belongs to the node.** From the first start on, the folder belongs to the node, with everything in it. `put`, `del`, `load`, `batch`, `compact` and `repair` on it end with exit code 3 and change nothing, also while the node is stopped. `node` on a folder that holds an ordinary store, or one whose `minikv.data` is gone, ends with exit code 3 and changes nothing. While the node is stopped, `get`, `scan` and `count` on its folder print what this node knows for sure to be safe on more than half of the nodes, in the form and with the exit codes of the [store](store.md#s4), and change nothing. If it also has newer writes of which it doesn't know that, they leave them out and say on stderr that there are some. So what they print can be behind the group: writes that the node hadn't heard of, and those of the last 5 seconds before it stopped, may be missing. But it is always what the group had at some moment, without the keys whose time is over by now ([N14](#n14)). `backup` on its folder goes by the same and says the same on stderr. It makes an ordinary store as [S23](store.md#s23) says, and N is the number of the last write that it shows. While the node runs, `get`, `scan`, `count` and `backup` end with exit code 3.
* <a id="n10"></a>**N10 v1 Started wrong.** `node` ends with exit code 2 and makes nothing if it is typed wrong: an ID that isn't digits or isn't a place in the list, more than 7 addresses, one that isn't `host:port` with a port from 1 to 65535, or the same one twice. It ends with exit code 3 if it can't listen on its address, or if another program runs a node on this folder. It also ends with exit code 3 if the folder belongs to a node that was started with another ID or another list before, even if only one address or the order is different: the list never changes for now. In all of these cases there is a message on stderr and nothing on stdout, and the files stay as they are.
* <a id="n12"></a>**N12 v1 Quiet, and with one list.** A node prints nothing on stdout. On stderr it says why it ends, for which nodes it waits ([N7](#n7)), that the name of another node can't be found, that another node was started with another list or has another history, and that nobody else can reach it: that is so if its own address is found as one that only its own computer reaches, like 127.0.1.1, while another one in the list is found as an address that isn't on this computer. If all addresses are on one computer, it says nothing about that. It says the same thing at most once in 10 seconds. Nodes whose lists differ don't work together: at least one of the two says so, and each goes on as if the other one weren't there.
* <a id="n13"></a>**N13 v2 Only one of them wins.** In a line `swap K OLD NEW`, K is what stands before the next space, OLD what stands before the one after it, and NEW is everything behind that, spaces and a ` ttl 5` too. OLD and NEW can be empty, so that two spaces follow K or the line ends with a space. If the second space is missing, or K, OLD or NEW isn't allowed by [S7](store.md#s7), the answer begins with `error`. The answer is `ok N` if the value of K was OLD, and then the `swap` is a `put K NEW`: everything that these rules say of a `put` holds for it. The answer is `no` if K had another value, or there was no such key, and then nothing is stored. Whether it says `ok` or `no`, it looks and writes at one place in the order of [N2](#n2), which lies between its question and its answer. So if many clients send a `swap` of the same key from the same OLD, to any nodes, and nobody stores OLD there again, only one of them hears `ok`, also if nodes stop, come back or are cut off meanwhile. If the node can say neither now, it answers `retry`, as [N3](#n3) says: the `swap` was carried out once or not at all, and that is settled in the same way as for a `put`. Like a `get` it may have made the end of the key count then. The command `minikv <dir> swap` in the folder of a node ends with exit code 3 and changes nothing, like the others in [N9](#n9) that write, whatever the value is.
  *Depends on:* [N1 v2](#n1), [N2 v1](#n2), [N3 v2](#n3), [N4 v3](#n4), [N9 v5](#n9)
* <a id="n14"></a>**N14 v1 A key ends for everybody.** After `put K V ttl SECONDS` the key is there until that many seconds have passed since the node that answers took the line, which it does when the lines before it on the same connection have had their turn. From then on it is gone, as if somebody had said `del K` at that moment: `get` says `none`, a `swap` says `no`, and an older value doesn't come back. The time is as safe as the value. It goes on while nodes are stopped or stand still, and a restart or another node that answers doesn't begin it anew. Only the last write of a key says when it ends: a `put` without `ttl` and a `swap` that says `ok` make the key stay for good, and a `put` with one begins anew. The clock of the computer whose node answers at that moment counts. So if the clocks of the computers differ, a key can end as much too early or too late as they differ, and never by more. But the end of a key has one place in the order of [N2](#n2), for everybody: once a node has answered as if the key had ended, with `none` or with `no`, no node ever answers again as if that `put` still counted. That holds whatever the clocks say, also if one of them is set back, and whichever nodes are stopped, come back or answer from then on. In the folder of a node that was stopped, `get` and `scan` leave out what has ended by the clock of this computer, and what this node knows to have ended for everybody.
  *Depends on:* [N1 v2](#n1), [N2 v1](#n2), [N4 v3](#n4), [N9 v5](#n9), [N13 v2](#n13)

## 4. Constraints

* The folder of a node holds two files: `minikv.node` with everything in it, and `minikv.txt`, which says in a sentence for people what this folder is. A third one, `minikv.node.new`, can be there for a while. `minikv.node` is written in the same way as the `minikv.data` of an ordinary [store](store.md), so what holds there for a loss of power, a full disk and damage holds for a node too. The versions before this one end with exit code 3 on such a folder and change nothing.
* One node after the other does the talking: at any time at most one can answer with something else than `retry`, and it asks the others each time before it answers. If it breaks, the others agree on a new one. That usually takes 1 to 3 seconds.
* A node never answers from what it alone has. So a node that was asleep for an hour can't say something old.
* The one that answers finds out by itself whether the value is OLD, in the order of all writes, and the others get only the `put` that comes of it. So nothing changes in the files or in what the nodes say to each other.
* A client that sends its `swap` again after `retry`, or after the connection broke, can hear `no` because the first one was carried out. Then `get` shows its own value. A script that wants to know who won stores something under the key that only it stores.
* What counts is the moment of the end, which stands in the write: what the clock said on the computer of the node that took the line, and the SECONDS. The clocks of the computers may differ. Nothing else goes by what they say, only by how long something takes.
* The one that answers finds out by its clock that a key has ended. Before it says so, it writes that down for the group like a write, and more than half have it on their disks. So the first answer after the end takes as long as a `put`, and is `retry` if too few nodes are there. That a key has ended gets no number.
* If the clock of one computer is wrong by an hour, keys can end an hour too early or too late while its node answers. What it has ended stays ended.
* A key that has ended takes its room in memory until somebody asks for it or writes it, and its room on the disk stays, as for every write.
* Clients get no other answer than before to any line but one that ends with ` ttl ` and digits, which got `error`. After the first such line that was stored, the versions before this one say that the folder of the node is damaged, with exit code 3, and change nothing. All nodes of a group run the same version.
* The nodes talk to each other over the same addresses, with connections of their own that begin with the line `minikv-node`, a version, the ID and the list. Nobody else has a reason to send such a line.
* The list has the same addresses in the same order on every node, and never changes. A node listens on its own address and on no other, also if nobody else can reach it there ([N12](#n12)).
* The files grow with every write, also with one that replaces another. Nothing makes them small for now. A node keeps every key in memory, and about 200 bytes for each write that there ever was, but not the values. When it starts, it reads its files once.
* There is no flag to switch this off. The command `node` is the switch: who doesn't use it gets the same answers and the same files as before. For `swap` and for `ttl` the line is the switch, which got `error` before. `repair` is for ordinary stores only. A node whose folder is damaged starts again with an empty one and gets everything back, but only while all the others are there, as [N7](#n7) says. Going back is possible with a client that reads what is there, or with `backup` from the folder of a stopped node, which makes an ordinary store with the times of the keys.
* Later changes may make the files smaller or let nodes pass lines on to each other. What a client sees now stays right then.

## 5. When things fail

* <a id="n11"></a>**N11 v1 Trouble ends the node.** If the disk of a node fails, is full or refuses something, or if the node notices that its files are damaged, cut short or gone, it ends with exit code 3 and a message on stderr, and gives no `ok` that isn't true. Nobody is told anything from damaged files. When it starts, it checks everything. While it runs, it checks what it reads. The other nodes go on without it, as [N5](#n5) says.
  *Depends on:* [N1 v2](#n1)

## 6. Out of scope

* Passwords and secrets on the network. Whoever reaches the port can read and write everything.
* Other computers or programs that pretend to be a node, and nodes that were changed on purpose.
* Adding nodes to a group, or taking them out of it.
* Moving an ordinary store into a group. A script can `scan` it and send the lines.
* `scan`, `count`, `batch` and `compact` over the network, and showing when a key ends.
* Telling whether the clock of a computer is right, or setting it.
* Doing a write at most once although the client sends it again. A `put` that is sent again after `retry` can count twice, and in between somebody else may have written the same key. A `swap` can count twice only if somebody has stored OLD again in between.
* A `swap` from a value with a space in it. In a line OLD can't have one, so on a node such a value can be stored by a `swap`, but not replaced by one.
* A group in which more than half of the folders were lost, or in which half or more are gone for good. The folders that are left can be read with `scan`, and `backup` makes ordinary stores from them. The same holds for folders that are damaged: if the only node of a group is damaged, or more than half of the nodes at once, there is nobody from whom they could get everything back. Such a group can't be brought back by an empty folder, and `repair` doesn't work there either.
* An older copy of a node's folder that somebody puts back. That can't be told from the right one, and answers may be wrong then. An empty folder is the way to go.
* Computers whose disk says that something is safe when it isn't.
