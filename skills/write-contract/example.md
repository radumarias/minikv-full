> **HUMAN PART, AI-SIMULATED.** (The first line of every page of a contract.)

# Shelf

Page version 1. Part of the contracts. Builds on nothing.

## 1. Goal

A shelf remembers books in the order in which they came.

## 2. Models and calls

`<!-- made from shelf.toml by scripts/contracts.py, don't edit -->` and `<!-- end of the generated part -->` stand here on lines of their own, without the quotes. The script fills in what is between them.

## 3. Rules

Each rule is one item in exactly this form, with its anchor. The last line is only there if it depends on another rule.

```
* <a id="b1"></a>**B1 v1 Nothing gets lost.** A book that was answered with `ok` is there after a restart.
* <a id="b2"></a>**B2 v1 In order.** `list` prints the books in the order in which they were added.
  *Depends on:* [B1 v1](#b1)
```

## 4. Constraints

* The shelf is one file, `shelf`, with a name on each line.

## 5. When things fail

Rules about failures stand here, in the same form.

## 6. Out of scope

Lending books.
