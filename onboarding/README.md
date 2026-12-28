# Onboarding: procedures for trying Slip on a code base

This branch is Slip's proof tool of 2026-12-28 (unlanded, parts not reviewed) plus this folder.
Start with [first-look.md](first-look.md) to build and try it.

| Procedure | What it answers |
|---|---|
| [`first-look.md`](first-look.md) | Does Slip's front end read this code base, and what stops a first namespace migration run? Read-only. |

Scripts used by the procedures are in this folder:

| Script | What it does |
|---|---|
| `mkdb.py` | writes a changed copy of a compilation database |
| `mkwhich.py`, `which.cpp` | show which standard library the front end reads |
| `gxx-wrapper.sh` | removes the front end’s GCC directory option before calling the build compiler |
| `counts.py` | prints the counts of a census and of a run, with no path, name or source text |
| `counts_test.py` | checks that |

## Rules common to every procedure

1. **Read-only unless the procedure says otherwise.** Slip writes only into the directories it is given.
2. **Reports about code that is not public hold no identifying text**: numbers, Slip's own words, compiler
   and library versions, and error texts with every identifier and path replaced.
3. **Report problems as observed.**
4. Say which commit you ran: `git rev-parse HEAD`.

## Updates

For an existing checkout of this branch, update the front end to the
revision named by the new checkout before rebuilding. Run these commands
from the top of the Slip checkout.

```bash
git pull --ff-only
git submodule update --init kiln
cargo build --release -p slip_cli --bin slip
./target/release/slip --version
git rev-parse HEAD
```

**v0.7, 2026-12-28 (evening)** cures five causes that stopped a run or
refused many readers. Three of the five parts are still in review.

- A read-only header that includes a file through a macro
  (`#include MACRO`) no longer refuses every reader, when only that
  library's own text defines the macro. Closed world only.
- A symbolic link inside a directory given as unobserved no longer stops
  a run.
- The front end takes GCC-only warning and code generation options in
  `g++` commands, and parses a constructor call form it rejected.
- A qualified name written over a line break is respelled.
- A call whose argument-dependent lookup another compiler searches wider
  no longer stops the run, unless the move touches a place that lookup
  names.

The front end's formats changed. Before the first v0.7 run, discard the
earlier tool's stores, baselines, precompiled headers, module files and
images. Use a fresh scratch directory. Repeat the parse census if the
previous tool refused any commands, since v0.7 may now read them. Then
follow [Part B](first-look.md#part-b-two-judgments) and run `counts.py`.

[Reading the result](first-look.md#reading-the-result) explains progress, symbol counts and compiler refusals.

A policy line that names an unnamed entity by its key (`@...`) is valid
only in the copy of the tree it was written for.

**v0.6, 2026-12-28** brings the compiler comparison and its counts.
Rebuild, then follow [first-look.md](first-look.md) for the GCC wrapper,
two judgments in Part B and an optional longer run in Part C. Run
`counts.py` to report the result. Figures from earlier versions for
a populated destination are superseded.
