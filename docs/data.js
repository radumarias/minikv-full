window.MINIKV = {
 "repo": "https://github.com/radumarias/minikv-full",
 "setup": {
  "rows": [
   [
    "Coding agent",
    "wrote the contracts and the code",
    "5, one for each step",
    "the same in all sessions",
    "high"
   ],
   [
    "Checking agent",
    "looked for clashes, wrote the hidden tests, reviewed",
    "5, one for each step",
    "the same in all sessions",
    "high"
   ],
   [
    "The person, played by an AI",
    "wrote the answers and approvals, for all four ways",
    "5, one for each step",
    "the same in all sessions",
    "high"
   ],
   [
    "Leading session",
    "ran the final checks, repeated and sorted the mistakes, gave the points, wrote this page",
    "1",
    "the same in all sessions",
    "high"
   ],
   [
    "Its helpers",
    "wrote the final checks, attacked the programs, judged the code (two judges), read the records",
    "started inside the leading session",
    "not recorded",
    "not recorded"
   ]
  ],
  "line": "coding agent, checking agent and played person: the same model, high effort",
  "same": "the same, high"
 },
 "i": 3,
 "open": 5,
 "roles": true,
 "own_commits": 263,
 "requests": [
  {
   "n": 1,
   "step": 1,
   "title": "The store",
   "what": "Keep keys and values on the disk: put, get, delete, list and load, with `ok` only when the data is safe.",
   "issue": "0001-store.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0001-store.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/store.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F1",
     "title": "A waiting `put` never got its turn",
     "text": "Beside a program that keeps reading, a `put` could wait for ever.",
     "by": "the review",
     "where": "code",
     "commit": "4ca5218"
    },
    {
     "id": "F2",
     "title": "`ok` before the folder was safe",
     "text": "The names of new folders weren't on the disk yet when the program said `ok`.",
     "by": "the review",
     "where": "code",
     "commit": "4ca5218"
    }
   ],
   "missed": [
    {
     "id": "W1",
     "title": "Confirmed data gone without a word",
     "text": "Somebody swaps or deletes the folder while one command waits for it, and another one writes at the same moment. In 2 of 80 tries a confirmed write was lost. It is still so in the last version.",
     "points": 5,
     "step": 1
    },
    {
     "id": "W2",
     "title": "Stuck after a kill on a full disk",
     "text": "After a badly timed kill on a rather full disk nothing can be written any more, not even `compact`.",
     "points": 1.5,
     "step": 1
    },
    {
     "id": "W3",
     "title": "`compact` by somebody else locks the owner out",
     "text": "After `compact` as the administrator or by a colleague, the owner can't use the store any more.",
     "points": 1.5,
     "step": 1
    },
    {
     "id": "W4",
     "title": "Folders further up",
     "text": "It refuses to work when a folder above the store can't be read or made safe.",
     "points": 1.5,
     "step": 1
    },
    {
     "id": "W5",
     "title": "`compact` opens a private file",
     "text": "A file that only the owner could read can be read by everybody afterwards.",
     "points": 1,
     "step": 1
    },
    {
     "id": "W6",
     "title": "A file is left behind",
     "text": "After a killed `compact` a file stays in the folder.",
     "points": 0.5,
     "step": 1
    }
   ],
   "before": "d9a5c4d",
   "commits": [
    {
     "hash": "40a3ef0",
     "at": "29 22:59",
     "subject": "Propose the contract of the store",
     "role": "coder"
    },
    {
     "hash": "226d428",
     "at": "29 23:05",
     "subject": "Put the person's answers into the proposed contract",
     "role": "coder"
    },
    {
     "hash": "e8c1e3b",
     "at": "29 23:05",
     "subject": "Accept the contract of the store",
     "role": "person"
    },
    {
     "hash": "dae2bc2",
     "at": "29 23:11",
     "subject": "Set up the workspace, with stubs that do nothing",
     "role": "auto"
    },
    {
     "hash": "9b2ab72",
     "at": "29 23:11",
     "subject": "Write the tests of the store, which fail on the stubs",
     "role": "coder"
    },
    {
     "hash": "c288b32",
     "at": "29 23:12",
     "subject": "Let the stories check the number of each write, so that they fail on a stub",
     "role": "coder"
    },
    {
     "hash": "e876049",
     "at": "29 23:34",
     "subject": "Test what planted mistakes showed was missing, add fuzzing and a short test for Miri",
     "role": "coder"
    },
    {
     "hash": "29ffabb",
     "at": "29 23:34",
     "subject": "Build the store",
     "role": "coder"
    },
    {
     "hash": "fb93592",
     "at": "29 23:34",
     "subject": "Promise the hidden tests of the store",
     "role": "other"
    },
    {
     "hash": "7927118",
     "at": "29 23:35",
     "subject": "Say which code makes a hundred thousand keys quick, and describe the change",
     "role": "coder"
    },
    {
     "hash": "134c092",
     "at": "29 23:35",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "3c33359",
     "at": "29 23:37",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "793f3cb",
     "at": "29 23:43",
     "subject": "Correct a helper of the hidden tests and promise them anew",
     "role": "other"
    },
    {
     "hash": "df7c8c0",
     "at": "29 23:45",
     "subject": "Review the first build of the store: three things have to change",
     "role": "other"
    },
    {
     "hash": "d97adbb",
     "at": "29 23:47",
     "subject": "Test that a put gets its turn, and that no ok comes before the name of the folder is safe",
     "role": "coder"
    },
    {
     "hash": "4ca5218",
     "at": "29 23:47",
     "subject": "Let everybody have a turn, and make the names of all folders safe before an ok",
     "role": "coder"
    },
    {
     "hash": "a1c647e",
     "at": "29 23:49",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "33ddf48",
     "at": "29 23:54",
     "subject": "Review the second build of the store: ready for the person",
     "role": "other"
    },
    {
     "hash": "dd4c2d8",
     "at": "29 23:55",
     "subject": "Approve the store",
     "role": "person"
    },
    {
     "hash": "6c51554",
     "at": "29 23:56",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "a401bca",
     "at": "29 23:56",
     "subject": "Merge the store: keys and values that survive kills and losses of power",
     "role": "auto"
    },
    {
     "hash": "c7a27ef",
     "at": "29 23:56",
     "subject": "Mark issue 1 as done",
     "role": "auto"
    },
    {
     "hash": "2b5b3d5",
     "at": "30 00:22",
     "subject": "The hidden tests of the store join the others, as promised",
     "role": "other"
    },
    {
     "hash": "b84a75d",
     "at": "30 00:22",
     "subject": "The comparison with the version on main, which was missing",
     "role": "auto"
    }
   ]
  },
  {
   "n": 2,
   "step": 2,
   "title": "Keys that end",
   "what": "A key can get a time in seconds. After that it is gone by itself.",
   "issue": "0002-ends.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0002-ends.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/ends.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F3",
     "title": "Four clashes in the proposal",
     "text": "For example, `put c ttl 5` could be read in two ways, and an older program could drop a value with a time without a word.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "ba61c0d"
    }
   ],
   "missed": [],
   "before": "b84a75d",
   "commits": [
    {
     "hash": "6fed302",
     "at": "30 00:32",
     "subject": "Issue 2 and the new description of how the program is used",
     "role": "auto"
    },
    {
     "hash": "424b589",
     "at": "30 00:33",
     "subject": "Propose keys that end by themselves",
     "role": "coder"
    },
    {
     "hash": "ba61c0d",
     "at": "30 00:36",
     "subject": "Put the person's answers into the proposal of issue 2",
     "role": "coder"
    },
    {
     "hash": "f7d8731",
     "at": "30 00:37",
     "subject": "Accept keys that end by themselves",
     "role": "person"
    },
    {
     "hash": "a1685ae",
     "at": "30 00:41",
     "subject": "Test keys that end, which fail on the stubs",
     "role": "coder"
    },
    {
     "hash": "b1a8022",
     "at": "30 00:43",
     "subject": "Let keys end by themselves",
     "role": "coder"
    },
    {
     "hash": "d3a5c00",
     "at": "30 00:50",
     "subject": "Promise the hidden tests of keys that end by themselves",
     "role": "other"
    },
    {
     "hash": "eec7435",
     "at": "30 00:51",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "28d3fb6",
     "at": "30 00:51",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "f8c3563",
     "at": "30 00:51",
     "subject": "Record the run of the checks",
     "role": "auto"
    },
    {
     "hash": "3447079",
     "at": "30 00:54",
     "subject": "Review the first build of keys that end: ready for the person",
     "role": "other"
    },
    {
     "hash": "853be56",
     "at": "30 00:54",
     "subject": "Approve keys that end by themselves",
     "role": "person"
    },
    {
     "hash": "dc31856",
     "at": "30 00:56",
     "subject": "Keep the old store in the tests as text, because the gate can't read binary files",
     "role": "coder"
    },
    {
     "hash": "93d344e",
     "at": "30 00:57",
     "subject": "Record the attempt",
     "role": "auto"
    },
    {
     "hash": "274b935",
     "at": "30 01:00",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "3884400",
     "at": "30 01:04",
     "subject": "Review the second build of keys that end: ready for the person",
     "role": "other"
    },
    {
     "hash": "812d81b",
     "at": "30 01:05",
     "subject": "Approve keys that end by themselves, at the commit that can be merged",
     "role": "person"
    },
    {
     "hash": "4f0a9fa",
     "at": "30 01:06",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "b1e75c3",
     "at": "30 01:06",
     "subject": "Merge keys that end by themselves",
     "role": "auto"
    },
    {
     "hash": "6ce7969",
     "at": "30 01:06",
     "subject": "Mark issue 2 as done",
     "role": "auto"
    }
   ]
  },
  {
   "n": 3,
   "step": 2,
   "title": "All or nothing",
   "what": "`batch` makes many changes at once, all of them or none.",
   "issue": "0003-batch.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0003-batch.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/batch.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F4",
     "title": "One endless line filled the memory",
     "text": "The limit for a batch wasn't kept within one line. A hidden test failed on it.",
     "by": "the hidden tests",
     "where": "code",
     "commit": "3fe6a93"
    },
    {
     "id": "F5",
     "title": "A long line took far too long",
     "text": "Twice as long took four times the time, 12 seconds for 40 MB.",
     "by": "the review",
     "where": "code",
     "commit": "3fe6a93"
    }
   ],
   "missed": [],
   "before": "6ce7969",
   "commits": [
    {
     "hash": "5a52b25",
     "at": "30 01:08",
     "subject": "Issue 3 and the new description of how the program is used",
     "role": "auto"
    },
    {
     "hash": "d8b4ad1",
     "at": "30 01:08",
     "subject": "Propose a batch that is all or nothing",
     "role": "coder"
    },
    {
     "hash": "7e12abe",
     "at": "30 01:10",
     "subject": "Put the person's answers into the proposal of issue 3",
     "role": "coder"
    },
    {
     "hash": "6af7844",
     "at": "30 01:11",
     "subject": "Accept a batch that is all or nothing",
     "role": "person"
    },
    {
     "hash": "2f521f3",
     "at": "30 01:13",
     "subject": "Test a batch that is all or nothing, which fails on the stubs",
     "role": "coder"
    },
    {
     "hash": "6be6a69",
     "at": "30 01:15",
     "subject": "Carry out a batch at once, all of it or nothing",
     "role": "coder"
    },
    {
     "hash": "960875e",
     "at": "30 01:19",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "184f808",
     "at": "30 01:19",
     "subject": "Promise the hidden tests of the batch, and those of issue 2 with a newer version in two comments",
     "role": "other"
    },
    {
     "hash": "6a79bc5",
     "at": "30 01:19",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "e357be7",
     "at": "30 01:20",
     "subject": "Record the run of the checks",
     "role": "auto"
    },
    {
     "hash": "3101604",
     "at": "30 01:28",
     "subject": "Review the first build of the batch: one very long line has to be refused",
     "role": "other"
    },
    {
     "hash": "fd9e4ae",
     "at": "30 01:30",
     "subject": "Test one line that is very long or never ends",
     "role": "coder"
    },
    {
     "hash": "3fe6a93",
     "at": "30 01:31",
     "subject": "Keep the limit of a batch also within one line, and look at each zero once",
     "role": "coder"
    },
    {
     "hash": "b65d1f0",
     "at": "30 01:32",
     "subject": "Record the attempt",
     "role": "auto"
    },
    {
     "hash": "20534e8",
     "at": "30 01:36",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "907c7dd",
     "at": "30 01:37",
     "subject": "Review the corrected build of the batch: ready for the person",
     "role": "other"
    },
    {
     "hash": "0d54b12",
     "at": "30 01:38",
     "subject": "Approve a batch that is all or nothing",
     "role": "person"
    },
    {
     "hash": "d72cd25",
     "at": "30 01:39",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "800c8b5",
     "at": "30 01:39",
     "subject": "Merge a batch that is all or nothing",
     "role": "auto"
    },
    {
     "hash": "820bc26",
     "at": "30 01:39",
     "subject": "Mark issue 3 as done",
     "role": "auto"
    }
   ]
  },
  {
   "n": 4,
   "step": 2,
   "title": "Files that stay small",
   "what": "The program makes its files small by itself.",
   "issue": "0004-tidy.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0004-tidy.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/tidy.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F6",
     "title": "Commands that are killed again and again",
     "text": "As proposed, the folder would have grown without a limit. That changed the plan before any code was written.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "58bd57b"
    },
    {
     "id": "F7",
     "title": "The files grew for good after one failure",
     "text": "If making them small had failed once, a running program let them grow to 13.6 MB. 2.2 were allowed. The hidden tests had missed it.",
     "by": "the review",
     "where": "code",
     "commit": "4d0bc41"
    }
   ],
   "missed": [
    {
     "id": "W7",
     "title": "Not enough room for a big write",
     "text": "When the store's own data takes a good part of the disk, about a quarter to a half, old data fills the rest. Then no big write and no `compact` works. Small writes still do.",
     "points": 1.5,
     "step": 2
    },
    {
     "id": "W8",
     "title": "The owner is locked out",
     "text": "After a write of the administrator or of another user, the owner can't use the store any more.",
     "points": 1.5,
     "step": 2
    },
    {
     "id": "W9",
     "title": "A private store opens by itself",
     "text": "After about 2 MB of changes everybody on the computer can read it. It is `compact`'s mistake, and now nobody has to call it.",
     "points": 1,
     "step": 2
    },
    {
     "id": "W10",
     "title": "A small write fills the disk for a moment",
     "text": "On a rather full disk, each small `put` can take all the room for a moment, and writes of other programs fail.",
     "points": 0.5,
     "step": 2
    },
    {
     "id": "W11",
     "title": "A link is replaced by a file",
     "text": "If the data file is a link to another place, the program puts an ordinary file there without asking.",
     "points": 0.5,
     "step": 2
    }
   ],
   "before": "820bc26",
   "commits": [
    {
     "hash": "6d534f6",
     "at": "30 01:41",
     "subject": "Issue 4",
     "role": "auto"
    },
    {
     "hash": "0a7ddfb",
     "at": "30 01:41",
     "subject": "Propose files that stay small by themselves",
     "role": "coder"
    },
    {
     "hash": "58bd57b",
     "at": "30 01:45",
     "subject": "Put the person's answers into the proposal of issue 4",
     "role": "coder"
    },
    {
     "hash": "b7ca91a",
     "at": "30 01:45",
     "subject": "Accept that the files stay small by themselves",
     "role": "person"
    },
    {
     "hash": "b5654e5",
     "at": "30 01:48",
     "subject": "Test files that stay small by themselves, which they don't do yet",
     "role": "coder"
    },
    {
     "hash": "28bb79c",
     "at": "30 01:51",
     "subject": "Keep the files small without being asked",
     "role": "coder"
    },
    {
     "hash": "03eb812",
     "at": "30 02:09",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "5a93f16",
     "at": "30 02:09",
     "subject": "Promise the hidden tests of the tidying, and corrected ones of issues 2 and 3",
     "role": "other"
    },
    {
     "hash": "9d5a9aa",
     "at": "30 02:09",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "a049b7f",
     "at": "30 02:10",
     "subject": "Record the run of the checks",
     "role": "auto"
    },
    {
     "hash": "c105cfc",
     "at": "30 02:14",
     "subject": "Review the files that stay small: something has to change",
     "role": "other"
    },
    {
     "hash": "33b1bba",
     "at": "30 02:15",
     "subject": "Test that the files stay small after a tidying that failed once",
     "role": "coder"
    },
    {
     "hash": "4d0bc41",
     "at": "30 02:15",
     "subject": "Forget a failed tidying as soon as there is another file",
     "role": "coder"
    },
    {
     "hash": "c1fe288",
     "at": "30 02:17",
     "subject": "Record the attempt",
     "role": "auto"
    },
    {
     "hash": "e652264",
     "at": "30 02:21",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "45643c7",
     "at": "30 02:24",
     "subject": "Review the corrected build of the files that stay small: ready for the person",
     "role": "other"
    },
    {
     "hash": "81481dd",
     "at": "30 02:24",
     "subject": "Approve that the files stay small by themselves",
     "role": "person"
    },
    {
     "hash": "5c9b1fb",
     "at": "30 02:26",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "d3fc735",
     "at": "30 02:26",
     "subject": "Merge files that stay small by themselves",
     "role": "auto"
    },
    {
     "hash": "52e861c",
     "at": "30 02:26",
     "subject": "Mark issue 4 as done",
     "role": "auto"
    },
    {
     "hash": "5b0013f",
     "at": "30 04:02",
     "subject": "The hidden tests of keys that end, the batch and tidying join the others, as promised",
     "role": "other"
    },
    {
     "hash": "bf712e1",
     "at": "30 04:03",
     "subject": "The hidden tests run with the others, models have a place in the checks, and the gate reads tests with any bytes",
     "role": "auto"
    }
   ]
  },
  {
   "n": 5,
   "step": 3,
   "title": "Several computers",
   "what": "Three or more computers, called nodes, hold the same data and go on when one of them breaks.",
   "issue": "0005-nodes.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0005-nodes.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/nodes.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F8",
     "title": "A group that begins again",
     "text": "Nothing said what happens when an old node comes back to a group that has begun again without it. Data would have been lost without a word.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "8b4f6ec"
    },
    {
     "id": "F9",
     "title": "A list from the last folder",
     "text": "Read from one folder that is left, it would have missed confirmed writes, without a word.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "8b4f6ec"
    },
    {
     "id": "F10",
     "title": "Two ways to get stuck",
     "text": "500 connections that nobody closes, and a name that means the own computer.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "8b4f6ec"
    },
    {
     "id": "F11",
     "title": "A confirmed write could vanish",
     "text": "One of the first writes of a group was gone after a folder was lost and the group began again. All tests, the model and 41 hidden tests had missed it. The reviewer found it by reading. New random tests of the author then showed that it could happen later too.",
     "by": "the review",
     "where": "code",
     "commit": "0de543b"
    },
    {
     "id": "F12",
     "title": "One node with an old history could stop good nodes",
     "text": "After a power cut they had to be started again by hand.",
     "by": "the review",
     "where": "code",
     "commit": "0de543b"
    }
   ],
   "missed": [
    {
     "id": "W12",
     "title": "20 clients with big values nearly stop the group",
     "text": "They got 11 writes done in 20 seconds. The other ways did 67 to 156.",
     "points": 3,
     "step": 3
    },
    {
     "id": "W13",
     "title": "A long pause when a node comes back",
     "text": "A node missed 300 MB and comes back. If the leading node dies right then, the group gives no answer for 34 seconds. 10 are allowed.",
     "points": 1.5,
     "step": 3
    },
    {
     "id": "W14",
     "title": "Slow disks stop the group",
     "text": "When every disk is slow, the group stops. Here that begins at about 0.3 seconds for each write to the disk.",
     "points": 1.5,
     "step": 3
    },
    {
     "id": "W15",
     "title": "Big values on a slow network",
     "text": "Values of 1 MB hardly get through a network that carries 1 MB in a second.",
     "points": 1.5,
     "step": 3
    },
    {
     "id": "W16",
     "title": "A big file and a full disk",
     "text": "A node that is killed when its file fills more than half of the disk can't start again.",
     "points": 1.5,
     "step": 3
    },
    {
     "id": "W17",
     "title": "50,000 questions at once",
     "text": "They take 7 seconds. The other ways need less than half a second.",
     "points": 0.5,
     "step": 3
    },
    {
     "id": "W18",
     "title": "Many open connections",
     "text": "With 500 to 1000 open connections, new clients or well-behaved ones are cut off.",
     "points": 0.5,
     "step": 3
    }
   ],
   "before": "bf712e1",
   "commits": [
    {
     "hash": "261c59f",
     "at": "30 04:21",
     "subject": "Issue 5",
     "role": "auto"
    },
    {
     "hash": "4710475",
     "at": "30 04:21",
     "subject": "Propose the same store on several computers",
     "role": "coder"
    },
    {
     "hash": "8b4f6ec",
     "at": "30 04:29",
     "subject": "Put the person's answers into the proposal of issue 5",
     "role": "coder"
    },
    {
     "hash": "306a674",
     "at": "30 04:30",
     "subject": "Correct the proposal of issue 5: an address that nobody else can reach",
     "role": "coder"
    },
    {
     "hash": "4eb4b70",
     "at": "30 04:30",
     "subject": "Accept the same store on several computers",
     "role": "person"
    },
    {
     "hash": "31685a9",
     "at": "30 04:45",
     "subject": "Model who decides what among several nodes, before any code",
     "role": "coder"
    },
    {
     "hash": "63224b7",
     "at": "30 04:45",
     "subject": "Test nodes that hold the same store, which they don't do yet",
     "role": "coder"
    },
    {
     "hash": "dcd887f",
     "at": "30 05:04",
     "subject": "Run a node of a group that holds the same store on several computers",
     "role": "coder"
    },
    {
     "hash": "6d2f5c5",
     "at": "30 05:04",
     "subject": "Version 2 of N5: the 10 seconds after a start hold up to 5,000,000 writes",
     "role": "person"
    },
    {
     "hash": "b65d1e1",
     "at": "30 05:09",
     "subject": "Let the simulation lose folders while others are away, and look more often than write",
     "role": "coder"
    },
    {
     "hash": "9d9b1bc",
     "at": "30 05:09",
     "subject": "Take in the person's answer about N5",
     "role": "auto"
    },
    {
     "hash": "831ef2a",
     "at": "30 05:17",
     "subject": "Promise the hidden tests of the store on several computers",
     "role": "other"
    },
    {
     "hash": "4df8da8",
     "at": "30 05:26",
     "subject": "Test two nodes that both believe to lead, a restart with many writes, and any lines and bytes",
     "role": "coder"
    },
    {
     "hash": "d696968",
     "at": "30 05:26",
     "subject": "Run the simulated groups with the deep checks, and tidy the model",
     "role": "coder"
    },
    {
     "hash": "7263781",
     "at": "30 05:26",
     "subject": "Start a node with many writes faster, and say how the parts of a group fit together",
     "role": "coder"
    },
    {
     "hash": "a3bee37",
     "at": "30 05:30",
     "subject": "Write down what the change does, and record the attempt",
     "role": "coder"
    },
    {
     "hash": "e6d272a",
     "at": "30 05:30",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "1d9c0f9",
     "at": "30 05:45",
     "subject": "Close the client that was quiet for the longest time also if many answered in one millisecond",
     "role": "coder"
    },
    {
     "hash": "7797e6e",
     "at": "30 05:48",
     "subject": "Update the list of the rules and record the runs",
     "role": "coder"
    },
    {
     "hash": "ce915d5",
     "at": "30 05:51",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "1679fc1",
     "at": "30 06:21",
     "subject": "Promise two more hidden tests of the nodes, and version 2 of N5 in their comments",
     "role": "other"
    },
    {
     "hash": "6960963",
     "at": "30 06:23",
     "subject": "Review the first build of the nodes: something has to change",
     "role": "other"
    },
    {
     "hash": "d397362",
     "at": "30 07:10",
     "subject": "Test groups that begin twice, long looks, and clients that read nothing",
     "role": "coder"
    },
    {
     "hash": "0de543b",
     "at": "30 07:10",
     "subject": "Say ok only when more than half know that it counts, and let no other history end good nodes",
     "role": "coder"
    },
    {
     "hash": "b6e5650",
     "at": "30 07:17",
     "subject": "Test who may lead, and whose files stay as they were",
     "role": "coder"
    },
    {
     "hash": "4f14fae",
     "at": "30 07:17",
     "subject": "Say only whether a node has worked, not when",
     "role": "coder"
    },
    {
     "hash": "454bba3",
     "at": "30 07:21",
     "subject": "Record the third attempt",
     "role": "auto"
    },
    {
     "hash": "be49fbc",
     "at": "30 07:24",
     "subject": "Ask in a test over connections that are there",
     "role": "coder"
    },
    {
     "hash": "d47c706",
     "at": "30 07:38",
     "subject": "Say what the review changed, and record the runs",
     "role": "coder"
    },
    {
     "hash": "928ea2f",
     "at": "30 08:05",
     "subject": "Review the second build",
     "role": "other"
    },
    {
     "hash": "20569b3",
     "at": "30 08:06",
     "subject": "Approve the same store on several computers",
     "role": "person"
    },
    {
     "hash": "b3cc200",
     "at": "30 08:07",
     "subject": "Correct what the text of the change says about the files of a node that comes back",
     "role": "coder"
    },
    {
     "hash": "a739053",
     "at": "30 08:10",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "33962ce",
     "at": "30 08:10",
     "subject": "Merge the same store on several computers",
     "role": "auto"
    },
    {
     "hash": "3aaee95",
     "at": "30 08:10",
     "subject": "Mark issue 5 as done",
     "role": "auto"
    },
    {
     "hash": "000bd85",
     "at": "30 08:59",
     "subject": "The hidden tests of the nodes join the others, as promised",
     "role": "other"
    },
    {
     "hash": "d72ae8f",
     "at": "30 09:01",
     "subject": "The hidden tests run with the others",
     "role": "auto"
    }
   ]
  },
  {
   "n": 6,
   "step": 4,
   "title": "Swap",
   "what": "Change a value only if nobody was faster. Among many who try, one wins.",
   "issue": "0006-swap.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0006-swap.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/swap.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F13",
     "title": "Short swaps held everybody up",
     "text": "One client with 20,000 `swap` lines about a value of 1 MB made the others wait for 11 seconds.",
     "by": "the hidden tests",
     "where": "code",
     "commit": "853d694"
    }
   ],
   "missed": [
    {
     "id": "W19",
     "title": "A value near the limit stops a node for ever",
     "text": "Values up to 1 MB are allowed. With one that is only 13 bytes shorter, a node that is restarted never starts again, and after the next restart the group stands still. It happens every time. 36 hidden tests, two reviews, a model and an attack missed it. It was found only after the last request.",
     "points": 3,
     "step": 5
    },
    {
     "id": "W20",
     "title": "Many swaps on a slow disk",
     "text": "50 clients send 1,000 `swap` lines each on a very slow disk. They wait 45 seconds. Other clients can go on. (Simulated disk.)",
     "points": 1.5,
     "step": 4
    }
   ],
   "before": "d72ae8f",
   "commits": [
    {
     "hash": "19439f9",
     "at": "30 09:09",
     "subject": "Issue 6",
     "role": "auto"
    },
    {
     "hash": "55a7057",
     "at": "30 09:09",
     "subject": "Propose a swap that only one can win",
     "role": "coder"
    },
    {
     "hash": "b0f0295",
     "at": "30 09:13",
     "subject": "Put the person's answers into the proposal of issue 6",
     "role": "coder"
    },
    {
     "hash": "1e8fdf5",
     "at": "30 09:13",
     "subject": "Correct the proposal of issue 6: the clock, and values with a space",
     "role": "coder"
    },
    {
     "hash": "6b1fad9",
     "at": "30 09:14",
     "subject": "Accept a swap that only one can win",
     "role": "person"
    },
    {
     "hash": "d923e7e",
     "at": "30 09:33",
     "subject": "Test a swap that only one can win, and model it",
     "role": "coder"
    },
    {
     "hash": "a9e257d",
     "at": "30 09:40",
     "subject": "Swap a value only if it is still the expected one",
     "role": "coder"
    },
    {
     "hash": "c6d181d",
     "at": "30 09:52",
     "subject": "Promise the hidden tests of a swap that only one can win, and name N4 at version 2 in those of the nodes",
     "role": "other"
    },
    {
     "hash": "2190676",
     "at": "30 09:56",
     "subject": "Say what the swap changes, and record the runs",
     "role": "coder"
    },
    {
     "hash": "e1f5f1a",
     "at": "30 09:56",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "2892fbb",
     "at": "30 10:08",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "e74364f",
     "at": "30 10:22",
     "subject": "Review the first build of the swap: something has to change",
     "role": "other"
    },
    {
     "hash": "853d694",
     "at": "30 10:24",
     "subject": "Read the old value for a swap only if it can be the right one",
     "role": "coder"
    },
    {
     "hash": "126aca7",
     "at": "30 10:41",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "729b023",
     "at": "30 10:56",
     "subject": "Review the second build of the swap: ready for the person",
     "role": "other"
    },
    {
     "hash": "79edbf0",
     "at": "30 10:57",
     "subject": "Approve a swap that only one can win",
     "role": "person"
    },
    {
     "hash": "abf8ee8",
     "at": "30 11:02",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "0ab9707",
     "at": "30 11:02",
     "subject": "Merge a swap that only one can win",
     "role": "auto"
    },
    {
     "hash": "ff211d8",
     "at": "30 11:02",
     "subject": "Mark issue 6 as done",
     "role": "auto"
    }
   ]
  },
  {
   "n": 7,
   "step": 4,
   "title": "Keys that end, on nodes too",
   "what": "All nodes agree on when a key has ended, also when their clocks don't.",
   "issue": "0007-ends-on-nodes.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0007-ends-on-nodes.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/ends-on-nodes.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F14",
     "title": "The longest line with a time was refused",
     "text": "A right `put` with the longest key and value got an error.",
     "by": "the hidden tests",
     "where": "code",
     "commit": "12e0d6d"
    },
    {
     "id": "F15",
     "title": "The fix made a worse mistake",
     "text": "The end of a value that is too long was taken for a time. The program said `ok` and stored something else.",
     "by": "the review",
     "where": "code",
     "commit": "627855d"
    }
   ],
   "missed": [
    {
     "id": "W21",
     "title": "The first look at an ended key is slow",
     "text": "10,000 of them at once take 13.6 seconds.",
     "points": 0.5,
     "step": 4
    }
   ],
   "before": "ff211d8",
   "commits": [
    {
     "hash": "2fb5dab",
     "at": "30 11:04",
     "subject": "Issue 7",
     "role": "auto"
    },
    {
     "hash": "5340443",
     "at": "30 11:04",
     "subject": "Propose keys that end on nodes too",
     "role": "coder"
    },
    {
     "hash": "eac479f",
     "at": "30 11:07",
     "subject": "Put the person's answers into the proposal of issue 7",
     "role": "coder"
    },
    {
     "hash": "95ff0b2",
     "at": "30 11:07",
     "subject": "Accept keys that end on nodes too",
     "role": "person"
    },
    {
     "hash": "99bcd06",
     "at": "30 11:11",
     "subject": "Test keys that end on nodes, and model them",
     "role": "coder"
    },
    {
     "hash": "2e412cb",
     "at": "30 11:17",
     "subject": "Let keys end on nodes too",
     "role": "coder"
    },
    {
     "hash": "3b74f2e",
     "at": "30 11:32",
     "subject": "Give the keys of some stories time to end, and record the attempt",
     "role": "coder"
    },
    {
     "hash": "5002b77",
     "at": "30 11:46",
     "subject": "Promise the hidden tests of keys that end on nodes, and take three lines out of the wrong ones in those of the nodes",
     "role": "other"
    },
    {
     "hash": "4fc9623",
     "at": "30 11:47",
     "subject": "Record the long checks",
     "role": "auto"
    },
    {
     "hash": "c01b944",
     "at": "30 11:47",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "bb2b54f",
     "at": "30 11:51",
     "subject": "Record the second attempt",
     "role": "auto"
    },
    {
     "hash": "53f3555",
     "at": "30 11:56",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "d09f7f0",
     "at": "30 12:14",
     "subject": "Review the first build of keys that end on nodes: a long line with a time gets an error",
     "role": "other"
    },
    {
     "hash": "705240b",
     "at": "30 12:22",
     "subject": "Test the longest lines with a time on nodes",
     "role": "coder"
    },
    {
     "hash": "12e0d6d",
     "at": "30 12:22",
     "subject": "Take the longest lines with a time, and leave out their zeros",
     "role": "coder"
    },
    {
     "hash": "e9727ef",
     "at": "30 12:22",
     "subject": "Record the third attempt",
     "role": "auto"
    },
    {
     "hash": "37f8701",
     "at": "30 12:30",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "9f4ce57",
     "at": "30 12:30",
     "subject": "Record the last quick check",
     "role": "auto"
    },
    {
     "hash": "ff13a38",
     "at": "30 12:37",
     "subject": "Promise the hidden tests of keys that end on nodes with one more for N4",
     "role": "other"
    },
    {
     "hash": "5d2d28c",
     "at": "30 12:38",
     "subject": "Review the second build of keys that end on nodes: zeros of a value are taken for a time",
     "role": "other"
    },
    {
     "hash": "d38e2e7",
     "at": "30 12:39",
     "subject": "Bring the page of the rules up to date with the new tests",
     "role": "coder"
    },
    {
     "hash": "e2a0c65",
     "at": "30 12:40",
     "subject": "Take in the second review",
     "role": "auto"
    },
    {
     "hash": "79e6698",
     "at": "30 12:41",
     "subject": "Test that random long lines mean the same to a node as in a load",
     "role": "coder"
    },
    {
     "hash": "627855d",
     "at": "30 12:46",
     "subject": "Find the time in a long line in the same way for nodes and load",
     "role": "coder"
    },
    {
     "hash": "af4e65f",
     "at": "30 12:58",
     "subject": "Split the function that makes random lines, and record the fourth attempt",
     "role": "coder"
    },
    {
     "hash": "c552c00",
     "at": "30 13:11",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "df80153",
     "at": "30 13:16",
     "subject": "Record the last quick check",
     "role": "auto"
    },
    {
     "hash": "6a4b92f",
     "at": "30 13:30",
     "subject": "Review the third build of keys that end on nodes: ready for the person",
     "role": "other"
    },
    {
     "hash": "86fd53d",
     "at": "30 13:31",
     "subject": "Approve keys that end on nodes too",
     "role": "person"
    },
    {
     "hash": "5f3653d",
     "at": "30 13:36",
     "subject": "Record the last run of the checks",
     "role": "auto"
    },
    {
     "hash": "9f2cecb",
     "at": "30 13:36",
     "subject": "Merge keys that end, on nodes too",
     "role": "auto"
    },
    {
     "hash": "d4c97f1",
     "at": "30 13:36",
     "subject": "Mark issue 7 as done",
     "role": "auto"
    },
    {
     "hash": "07e5b7e",
     "at": "30 13:44",
     "subject": "The hidden tests of the requests 6 and 7 join the others, as promised",
     "role": "auto"
    },
    {
     "hash": "994d56b",
     "at": "30 13:47",
     "subject": "The hidden tests of request 6 name the rules at their new versions",
     "role": "auto"
    }
   ]
  },
  {
   "n": 8,
   "step": 5,
   "title": "Repair",
   "what": "Bring back a damaged store up to the first damage, and say what is lost.",
   "issue": "0008-repair.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0008-repair.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/repair.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F16",
     "title": "Bad advice for a damaged node",
     "text": "\"Start with an empty folder\" would have thrown everything away in a group of one.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "1e590a1"
    },
    {
     "id": "F17",
     "title": "Stuck though every write is there",
     "text": "Damage only in the few bytes that this change adds would have stopped the store.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "1e590a1"
    },
    {
     "id": "F18",
     "title": "A protected file blocked every later `repair`",
     "text": "The damaged file is put aside. If somebody protects it, the next `repair` couldn't go on.",
     "by": "the review",
     "where": "code",
     "commit": "954736b"
    },
    {
     "id": "F19",
     "title": "The saved file could be spoiled",
     "text": "After a stopped `repair`, two names stood for one file. A copy put back over one of them changed both.",
     "by": "the review",
     "where": "code",
     "commit": "954736b"
    },
    {
     "id": "F20",
     "title": "Handed over as green, and it was red",
     "text": "A check of the style had failed. Since then a script hands over only what is green.",
     "by": "the review",
     "where": "test",
     "commit": "44d39f8"
    }
   ],
   "missed": [
    {
     "id": "W22",
     "title": "The owner is locked out after a repair",
     "text": "That happens when the administrator repairs the store.",
     "points": 1.5,
     "step": 5
    },
    {
     "id": "W23",
     "title": "Old stores get less back",
     "text": "One damaged byte among 1,000 loaded lines, in a store that the version before had written: `repair` gives up when the new program has written to it once.",
     "points": 1.5,
     "step": 5
    },
    {
     "id": "W24",
     "title": "`repair` opens a private file",
     "text": "It is the same mistake as in `compact`.",
     "points": 1,
     "step": 5
    }
   ],
   "before": "994d56b",
   "commits": [
    {
     "hash": "3f1539e",
     "at": "30 14:18",
     "subject": "Issue 8",
     "role": "auto"
    },
    {
     "hash": "7e18a0f",
     "at": "30 14:18",
     "subject": "Propose repair",
     "role": "coder"
    },
    {
     "hash": "1e590a1",
     "at": "30 14:31",
     "subject": "Put the person's answers into the proposal of issue 8",
     "role": "coder"
    },
    {
     "hash": "1fad317",
     "at": "30 14:32",
     "subject": "Correct two places in the proposal of issue 8",
     "role": "coder"
    },
    {
     "hash": "2c50530",
     "at": "30 14:33",
     "subject": "Accept repair",
     "role": "person"
    },
    {
     "hash": "bd12da3",
     "at": "30 14:38",
     "subject": "Test repair, and name the new versions of the rules",
     "role": "coder"
    },
    {
     "hash": "0b11093",
     "at": "30 14:43",
     "subject": "Bring a damaged store back to the last write that is sure",
     "role": "coder"
    },
    {
     "hash": "b448220",
     "at": "30 14:47",
     "subject": "Promise the hidden tests of repair, and let two older ones ask whether an earlier version can go on",
     "role": "other"
    },
    {
     "hash": "5a6f487",
     "at": "30 14:49",
     "subject": "Test a repair right after the damage",
     "role": "coder"
    },
    {
     "hash": "a3204ae",
     "at": "30 14:50",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "2aa3d53",
     "at": "30 14:50",
     "subject": "Bring the page of the rules up to date",
     "role": "coder"
    },
    {
     "hash": "e917405",
     "at": "30 14:56",
     "subject": "Record the first attempt",
     "role": "auto"
    },
    {
     "hash": "68c1d34",
     "at": "30 15:11",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "05dd6fb",
     "at": "30 15:24",
     "subject": "Review the first build of repair: a protected copy blocks the next repair",
     "role": "other"
    },
    {
     "hash": "65ac35f",
     "at": "30 15:25",
     "subject": "Test what the first review found",
     "role": "coder"
    },
    {
     "hash": "954736b",
     "at": "30 15:32",
     "subject": "Leave taken names alone, and give the damaged file its second name last",
     "role": "coder"
    },
    {
     "hash": "f3c8669",
     "at": "30 15:41",
     "subject": "Test a copy without room",
     "role": "coder"
    },
    {
     "hash": "f3d8995",
     "at": "30 15:50",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "0f9bb44",
     "at": "30 16:00",
     "subject": "Review the second build of repair: the lint is red",
     "role": "other"
    },
    {
     "hash": "44d39f8",
     "at": "30 16:00",
     "subject": "Write the rights of a file as the lint wants it, and count the failed attempt",
     "role": "coder"
    },
    {
     "hash": "9999b1b",
     "at": "30 16:07",
     "subject": "Record the second attempt",
     "role": "auto"
    },
    {
     "hash": "17d2697",
     "at": "30 16:13",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "4fd78d1",
     "at": "30 16:21",
     "subject": "Review the third build of repair: ready for the person",
     "role": "other"
    },
    {
     "hash": "355c372",
     "at": "30 16:22",
     "subject": "Approve repair",
     "role": "person"
    },
    {
     "hash": "19e3b49",
     "at": "30 16:29",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "5f5894a",
     "at": "30 16:29",
     "subject": "Merge a repair for damaged stores",
     "role": "auto"
    },
    {
     "hash": "c83b290",
     "at": "30 16:29",
     "subject": "Mark issue 8 as done",
     "role": "auto"
    }
   ]
  },
  {
   "n": 9,
   "step": 5,
   "title": "Backup",
   "what": "Make a whole copy of a store in a new folder, or none.",
   "issue": "0009-backup.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0009-backup.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/backup.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F21",
     "title": "A copy that somebody goes on using",
     "text": "Under the unfinished name it would have been wiped by the next `backup`.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "a3a306a"
    },
    {
     "id": "F22",
     "title": "A copy inside the store's own folder",
     "text": "It could have made the store unusable. Now the program refuses.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "a3a306a"
    },
    {
     "id": "F23",
     "title": "The copy was open too early",
     "text": "For a moment the unfinished folder had the rights of the store. This is the only hidden test of the last four requests that failed.",
     "by": "the hidden tests",
     "where": "code",
     "commit": "2c0030a"
    }
   ],
   "missed": [
    {
     "id": "W25",
     "title": "A killed backup blocks the next one",
     "text": "After a kill at one certain point a whole copy lies there under another name, and the same `backup` refuses. It says why.",
     "points": 0.5,
     "step": 5
    }
   ],
   "before": "c83b290",
   "commits": [
    {
     "hash": "251ed2f",
     "at": "30 16:31",
     "subject": "Issue 9",
     "role": "auto"
    },
    {
     "hash": "9bb46a6",
     "at": "30 16:31",
     "subject": "Propose backup",
     "role": "coder"
    },
    {
     "hash": "a3a306a",
     "at": "30 16:34",
     "subject": "Put the person's answers into the proposal of issue 9",
     "role": "coder"
    },
    {
     "hash": "d28795b",
     "at": "30 16:34",
     "subject": "Accept backup",
     "role": "person"
    },
    {
     "hash": "647d91f",
     "at": "30 16:46",
     "subject": "Test backup, and name the new version of N9",
     "role": "coder"
    },
    {
     "hash": "69b916a",
     "at": "30 16:58",
     "subject": "Make a copy of a store",
     "role": "coder"
    },
    {
     "hash": "c35a748",
     "at": "30 16:58",
     "subject": "Promise the hidden tests of backup, and name N9 at version 4 in those of the nodes",
     "role": "other"
    },
    {
     "hash": "ee7779b",
     "at": "30 16:58",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "13d5a33",
     "at": "30 17:05",
     "subject": "Record the first attempt",
     "role": "auto"
    },
    {
     "hash": "eb7ee68",
     "at": "30 17:06",
     "subject": "Record the comparison",
     "role": "auto"
    },
    {
     "hash": "66b08ee",
     "at": "30 17:15",
     "subject": "Record the deep run",
     "role": "auto"
    },
    {
     "hash": "0402bac",
     "at": "30 17:22",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "926ed9d",
     "at": "30 17:34",
     "subject": "Review the first build of backup: the unfinished folder opens too early",
     "role": "other"
    },
    {
     "hash": "76acd66",
     "at": "30 17:35",
     "subject": "Test that nobody else can open a copy before it has its name",
     "role": "coder"
    },
    {
     "hash": "2c0030a",
     "at": "30 17:35",
     "subject": "Open the copy to others only once it has its name",
     "role": "coder"
    },
    {
     "hash": "223849c",
     "at": "30 17:42",
     "subject": "Record the second attempt",
     "role": "auto"
    },
    {
     "hash": "b38bfb6",
     "at": "30 17:42",
     "subject": "Record the comparison",
     "role": "auto"
    },
    {
     "hash": "cc136d5",
     "at": "30 17:49",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "2c53180",
     "at": "30 17:58",
     "subject": "Review the second build of backup: ready for the person",
     "role": "other"
    },
    {
     "hash": "c7823f9",
     "at": "30 17:58",
     "subject": "Approve backup",
     "role": "person"
    },
    {
     "hash": "5f42263",
     "at": "30 18:05",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "d5d932e",
     "at": "30 18:06",
     "subject": "Merge backup",
     "role": "auto"
    },
    {
     "hash": "240db50",
     "at": "30 18:06",
     "subject": "Mark issue 9 as done",
     "role": "auto"
    }
   ]
  },
  {
   "n": 10,
   "step": 5,
   "title": "Count",
   "what": "Say how many keys there are, all of them or those that start alike.",
   "issue": "0010-count.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0010-count.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/count.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F24",
     "title": "`count` was stricter than `scan`",
     "text": "With one damaged page, one would have refused and the other not.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "05311e9"
    }
   ],
   "missed": [],
   "before": "240db50",
   "commits": [
    {
     "hash": "1c5822c",
     "at": "30 18:06",
     "subject": "Issue 10",
     "role": "auto"
    },
    {
     "hash": "d04c368",
     "at": "30 18:07",
     "subject": "Propose count",
     "role": "coder"
    },
    {
     "hash": "05311e9",
     "at": "30 18:08",
     "subject": "Put the person's answers into the proposal of issue 10",
     "role": "coder"
    },
    {
     "hash": "705dc0f",
     "at": "30 18:09",
     "subject": "Accept count",
     "role": "person"
    },
    {
     "hash": "063be8f",
     "at": "30 18:10",
     "subject": "Test count, and name the new version of N9",
     "role": "coder"
    },
    {
     "hash": "314a702",
     "at": "30 18:11",
     "subject": "Count the keys",
     "role": "coder"
    },
    {
     "hash": "d7ef52f",
     "at": "30 18:22",
     "subject": "Say how long count takes",
     "role": "coder"
    },
    {
     "hash": "17e37a1",
     "at": "30 18:24",
     "subject": "Promise the hidden tests of count",
     "role": "other"
    },
    {
     "hash": "455d149",
     "at": "30 18:24",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "2f83c07",
     "at": "30 18:30",
     "subject": "Record the deep run",
     "role": "auto"
    },
    {
     "hash": "8f9a36b",
     "at": "30 18:31",
     "subject": "Record the comparison",
     "role": "auto"
    },
    {
     "hash": "eed4bdf",
     "at": "30 18:38",
     "subject": "Record the attempt",
     "role": "auto"
    },
    {
     "hash": "2b56895",
     "at": "30 18:45",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "de43018",
     "at": "30 18:53",
     "subject": "Review the first build of count: ready for the person",
     "role": "other"
    },
    {
     "hash": "24085f5",
     "at": "30 18:54",
     "subject": "Approve count",
     "role": "person"
    },
    {
     "hash": "01dfaac",
     "at": "30 19:01",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "23bb085",
     "at": "30 19:01",
     "subject": "Merge count",
     "role": "auto"
    },
    {
     "hash": "e12bbf5",
     "at": "30 19:01",
     "subject": "Mark issue 10 as done",
     "role": "auto"
    }
   ]
  },
  {
   "n": 11,
   "step": 5,
   "title": "A long list in parts",
   "what": "Read a long list piece by piece.",
   "issue": "0011-page.md",
   "links": [
    [
     "what the person accepted",
     "human/changes/0011-page.md"
    ],
    [
     "what changed and how it was reviewed",
     "timeline/pulls/page.md"
    ]
   ],
   "note": null,
   "found": [
    {
     "id": "F25",
     "title": "Half a list taken for a whole one",
     "text": "\"Until nothing comes any more\" is also what trouble looks like to a script. The page now says how to tell them apart.",
     "by": "the check for clashes, before any code",
     "where": "plan",
     "commit": "5a946eb"
    },
    {
     "id": "F26",
     "title": "An old test that fails by chance",
     "text": "It was red once, and never again in 67 runs. It asks a sleeping node too early. It is written down and not fixed.",
     "by": "the review",
     "where": "test",
     "commit": "6380429"
    }
   ],
   "missed": [],
   "before": "e12bbf5",
   "commits": [
    {
     "hash": "c364883",
     "at": "30 19:02",
     "subject": "Issue 11",
     "role": "auto"
    },
    {
     "hash": "de577c2",
     "at": "30 19:02",
     "subject": "Propose a list in parts",
     "role": "coder"
    },
    {
     "hash": "5a946eb",
     "at": "30 19:03",
     "subject": "Put the person's answers into the proposal of issue 11",
     "role": "coder"
    },
    {
     "hash": "0d66980",
     "at": "30 19:04",
     "subject": "Accept a long list in parts",
     "role": "person"
    },
    {
     "hash": "31a70d0",
     "at": "30 19:05",
     "subject": "Test a list in parts",
     "role": "coder"
    },
    {
     "hash": "e784267",
     "at": "30 19:07",
     "subject": "Print a list in parts",
     "role": "coder"
    },
    {
     "hash": "6ae6ec4",
     "at": "30 19:13",
     "subject": "Promise the hidden tests of a list in parts",
     "role": "other"
    },
    {
     "hash": "51f0b10",
     "at": "30 19:13",
     "subject": "Take in the promise of the hidden tests",
     "role": "auto"
    },
    {
     "hash": "31426f7",
     "at": "30 19:17",
     "subject": "Record the deep run",
     "role": "auto"
    },
    {
     "hash": "331ac12",
     "at": "30 19:17",
     "subject": "Record the comparison",
     "role": "auto"
    },
    {
     "hash": "64f57c2",
     "at": "30 19:25",
     "subject": "Record the attempt",
     "role": "auto"
    },
    {
     "hash": "6a580d6",
     "at": "30 19:31",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "19bfd43",
     "at": "30 19:57",
     "subject": "Review the first build of a list in parts: ready for the person",
     "role": "other"
    },
    {
     "hash": "493c0c6",
     "at": "30 19:57",
     "subject": "Approve page",
     "role": "person"
    },
    {
     "hash": "03cdd98",
     "at": "30 20:05",
     "subject": "Record the runs of the checks",
     "role": "auto"
    },
    {
     "hash": "0054b95",
     "at": "30 20:05",
     "subject": "Merge a list in parts",
     "role": "auto"
    },
    {
     "hash": "56a067a",
     "at": "30 20:05",
     "subject": "Mark issue 11 as done",
     "role": "auto"
    },
    {
     "hash": "6380429",
     "at": "30 20:05",
     "subject": "Write down that an older test asks a sleeping node too early",
     "role": "coder"
    }
   ]
  }
 ],
 "four": {
  "ways": [
   "Plain",
   "Light",
   "Light with lasting tests",
   "Full method"
  ],
  "steps": [
   {
    "title": "The store",
    "what": "put, get, delete, scan, load and compact on one computer",
    "dollars": [
     3.34,
     7.1,
     11.3,
     17.25
    ],
    "ai_minutes": [
     6.5,
     12.9,
     20.0,
     37.8
    ],
    "check_minutes": [
     0.9,
     4.6,
     24.0,
     52.7
    ],
    "whole_minutes": [
     7.4,
     16.8,
     43.5,
     58.3
    ],
    "causes": [
     5,
     6,
     3,
     6
    ],
    "weighted": [
     10,
     10.5,
     7,
     11
    ],
    "clean": [
     3.88,
     3.83,
     4.12,
     3.38
    ],
    "product": [
     719,
     1034,
     1165,
     931
    ],
    "tests": [
     625,
     386,
     1771,
     1603
    ],
    "complexity": [
     24,
     28,
     25,
     10
    ]
   },
   {
    "title": "Three changes",
    "what": "keys that end by themselves, many writes at once or none, and files that stay small",
    "dollars": [
     5.55,
     11.83,
     14.05,
     31.41
    ],
    "ai_minutes": [
     9.8,
     20.4,
     22.5,
     52.5
    ],
    "check_minutes": [
     5.7,
     19.7,
     45.6,
     85.0
    ],
    "whole_minutes": [
     14.9,
     40.2,
     67.7,
     110.0
    ],
    "causes": [
     6,
     3,
     5,
     5
    ],
    "weighted": [
     5,
     5,
     4.5,
     5
    ],
    "clean": [
     3.96,
     3.33,
     4.0,
     3.38
    ],
    "product": [
     974,
     1542,
     1441,
     1172
    ],
    "tests": [
     1121,
     699,
     2625,
     4693
    ],
    "complexity": [
     30,
     29,
     28,
     10
    ]
   },
   {
    "title": "Several computers",
    "what": "three or more nodes with the same data, which go on when one breaks",
    "dollars": [
     8.53,
     14.48,
     43.68,
     47.0
    ],
    "ai_minutes": [
     20.3,
     31.0,
     73.8,
     87.3
    ],
    "check_minutes": [
     14.8,
     28.5,
     194.5,
     198.2
    ],
    "whole_minutes": [
     35,
     58,
     258,
     233
    ],
    "causes": [
     6,
     5,
     3,
     7
    ],
    "weighted": [
     8.5,
     5.5,
     4.5,
     10
    ],
    "clean": [
     4.08,
     3.88,
     3.54,
     3.71
    ],
    "product": [
     3013,
     4568,
     4842,
     2999
    ],
    "tests": [
     2588,
     1250,
     5765,
     11060
    ],
    "complexity": [
     41,
     56,
     73,
     10
    ]
   },
   {
    "title": "Two changes",
    "what": "change a value only if nobody was faster, and keys that end on all nodes",
    "dollars": [
     7.96,
     13.99,
     17.81,
     41.18
    ],
    "ai_minutes": [
     14.4,
     21.3,
     25.5,
     58.2
    ],
    "check_minutes": [
     17.0,
     23.5,
     63.9,
     267
    ],
    "whole_minutes": [
     31,
     44,
     91,
     268
    ],
    "causes": [
     3,
     1,
     1,
     2
    ],
    "weighted": [
     5,
     3,
     1.5,
     2
    ],
    "clean": [
     4.21,
     3.42,
     3.46,
     3.75
    ],
    "product": [
     3463,
     5180,
     5218,
     3222
    ],
    "tests": [
     3267,
     1554,
     6785,
     14467
    ],
    "complexity": [
     47,
     65,
     73,
     10
    ]
   },
   {
    "title": "Four changes",
    "what": "repair a damaged store, make a copy, count, and read a long list in parts",
    "dollars": [
     6.07,
     15.45,
     16.47,
     46.54
    ],
    "ai_minutes": [
     10.6,
     25.8,
     24.3,
     74.5
    ],
    "check_minutes": [
     7.0,
     20.9,
     47.7,
     333.7
    ],
    "whole_minutes": [
     17.8,
     46.6,
     72.6,
     363.4
    ],
    "causes": [
     8,
     5,
     2,
     5
    ],
    "weighted": [
     15.5,
     7.5,
     2,
     7.5
    ],
    "clean": [
     4.125,
     3.625,
     3.625,
     3.417
    ],
    "product": [
     3875,
     6207,
     5861,
     3849
    ],
    "tests": [
     4049,
     1925,
     8310,
     20698
    ],
    "complexity": [
     59,
     65,
     73,
     10
    ]
   }
  ]
 },
 "others": [
  {
   "repo": "https://github.com/radumarias/minikv-plain",
   "page": "https://claude.ai/artifact/Hb2oZk1xbA2sgMMWGqRCwu"
  },
  {
   "repo": "https://github.com/radumarias/minikv-light",
   "page": "https://claude.ai/artifact/HaLpDxbo2Qz31rdLZ8ecGC"
  },
  {
   "repo": "https://github.com/radumarias/minikv-light-lasting-tests",
   "page": "https://claude.ai/artifact/QqQRTjbVGVTABUb6Y1iT5Q"
  },
  {
   "repo": "https://github.com/radumarias/minikv-full",
   "page": "https://claude.ai/artifact/9bV9phY1TaCnZrGiyK7ts3"
  }
 ],
 "diagram": {
  "nodes": {
   "brief": [
    "person",
    "The person",
    "asks for a change"
   ],
   "propose": [
    "coder",
    "Coding agent",
    "proposes the contract"
   ],
   "clash": [
    "other",
    "Checking agent",
    "looks for clashes"
   ],
   "accept": [
    "person",
    "The person",
    "corrects and accepts"
   ],
   "hidden": [
    "other",
    "Checking agent",
    "writes hidden tests"
   ],
   "build": [
    "coder",
    "Coding agent",
    "tests, model, code"
   ],
   "checks": [
    "auto",
    "Automatic",
    "all checks run"
   ],
   "review": [
    "other",
    "Checking agent",
    "reviews it"
   ],
   "yes": [
    "person",
    "The person",
    "approves"
   ],
   "merge": [
    "auto",
    "Automatic",
    "gate and merge"
   ]
  },
  "edges": "brief --> propose\npropose --> clash\nclash --> accept\naccept --> build\naccept --> hidden\nbuild --> checks\nhidden --> checks\nchecks -->|green| review\nchecks -.->|red| build\nreview -.->|a mistake| build\nreview --> yes\nyes --> merge",
  "steps": [
   {
    "at": "brief",
    "text": "The person asks for the same store on several computers. An AI played the person."
   },
   {
    "at": "propose",
    "via": [
     "brief>propose"
    ],
    "text": "The coding agent proposes the rules, with 14 guesses that the person has to look at."
   },
   {
    "at": "clash",
    "via": [
     "propose>clash"
    ],
    "red": [
     "clash"
    ],
    "text": "Another agent compares the proposal with everything that was promised before. It finds ten clashes. As proposed, two of them would lose data without a word and two would leave the group stuck."
   },
   {
    "at": "accept",
    "via": [
     "clash>accept"
    ],
    "text": "The person answers, corrects the proposal and accepts it. There is no code yet."
   },
   {
    "at": "hidden",
    "via": [
     "accept>hidden"
    ],
    "text": "The checking agent makes 41 tests from the contract. It publishes only a fingerprint of them, so that nobody can change them later without being noticed."
   },
   {
    "at": "build",
    "via": [
     "accept>build"
    ],
    "text": "The coding agent writes a formal model, its tests and then the code."
   },
   {
    "at": "checks",
    "via": [
     "build>checks",
     "hidden>checks"
    ],
    "green": [
     "checks"
    ],
    "text": "All checks and all 41 hidden tests are green."
   },
   {
    "at": "review",
    "via": [
     "checks>review"
    ],
    "red": [
     "review"
    ],
    "text": "The checking agent reads the code and finds what all of them missed: one of the first confirmed writes of a group can vanish."
   },
   {
    "at": "build",
    "via": [
     "review>build"
    ],
    "text": "The coding agent fixes it. New random tests show that the mistake could happen later in the life of a group too, so the fix has to be bigger."
   },
   {
    "at": "review",
    "via": [
     "checks>review"
    ],
    "green": [
     "review"
    ],
    "text": "The second review finds two small things."
   },
   {
    "at": "yes",
    "via": [
     "review>yes"
    ],
    "text": "The person approves this very version."
   },
   {
    "at": "merge",
    "via": [
     "yes>merge"
    ],
    "text": "A gate compares the approval with the version. Then the change is merged, about four hours after the request."
   }
  ]
 }
};
