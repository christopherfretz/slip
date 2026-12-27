WP-799: the compiled code decides about a row that differs

A populated destination changes what a template could find in many places where it does not change what the template finds. Verify sees a row that differs and refuses the reader. With ladders, in a closed world, such a reader is now accepted if the comparison of the compiled code (WP-713) finds it equal, under the conditions of WP-794.

- **What can be released:** `derived_changed` rows and undecided rows. A callee, a type, a chosen specialization or a value that differs refuses as before, and so does an undecided declaration of the reader's own unless both images leave it undecided in the same way.
- **Where the row happened** (section 56 of a verify shard): in code that the reader compiles, at a class made from a template, in code that another reader compiles, in code that nobody compiles, or not known. A row whose place is not known holds its reader.
- **The list:** every released row is counted by class. Each one that the reader does not compile itself is printed with file and line. Rows that can have further places (front end WP-6645) are marked.
- **`--hold-unseen-rows`** releases only rows wholly in code that the reader compiles.

**Limit.** For code that no command of the build compiles, verify knows that the found set changed, and the run publishes all the same. A later instantiation, a build with other macros or a user outside of the database can get the other function, and a populated destination makes that likelier. The list is the record of it.

**Known limits**
- The front end can certify a row as whole that is not. In code that the reader does not compile, that is neither compared nor listed.
- Right programs that are refused: a row in the initialiser of a variable or a static data member; a concept checked in the body of a function template; a structured binding at namespace scope that moves.
- A symbol that the demangler does not read and that names both roots gives no answer, so its reader is held. The numbers are in the contract.

The contract is `spec/landed/migrate/WP-799.md`.

**Measured** (each figure with compiler, standard, Clang level, library, and whether the destination is full or empty; the four add up to the readers)

| run | decided by the records alone (an upper bound) | accepted with equal undecided rows | accepted only by the comparison | held |
|---|---|---|---|---|
| library slice, engine | OPEN | OPEN | OPEN | OPEN |
| library slice, ladders | OPEN | OPEN | OPEN | OPEN |
| 104 units, destination full | OPEN | OPEN | OPEN | OPEN |

"Accepted only by the comparison", by the class of the row: compiled here / at a class / compiled by another reader / compiled by no reader: OPEN.
Wrong results: OPEN. CI cost, head against main: OPEN.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
