> **HUMAN PART, AI-SIMULATED.**

# Contracts

Page version 11. A contract says what a part takes in, what it gives back and what it must never break. Each part has a page of its own.
Every rule has an ID and a version, like `S4 v1`. Code, tests and decisions refer to rules by ID.
Signatures are part of the contract. How the inside works is up to the author.

## What is on a page

1. **Goal:** what the part is for, in a sentence or two.
2. **Models and calls:** what there is, what each call takes and returns, and an example of each. This part is made from the `.toml` file next to the page.
3. **Rules:** what must always hold.
4. **Constraints:** limits, file names and layouts.
5. **When things fail:** the rules about damage and failure.
6. **Out of scope:** what nobody should expect.

## The parts

| Part | What it is for | Rules |
|---|---|---|
| [Store](store.md) | Keys and values on the disk, and the commands of `minikv` | S1 to S26 |
| [Nodes](nodes.md) | The same store on several computers, for clients on the network | N1 to N14 |
