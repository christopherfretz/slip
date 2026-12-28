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

The branch only moves forward. `git pull` brings newer procedures and a newer tool; rebuild after a pull.

**v0.6, 2026-12-28** brings the compiler comparison and its counts.
Rebuild, then follow [first-look.md](first-look.md) for the GCC wrapper,
two judgments in Part B and an optional longer run in Part C. Run
`counts.py` to report the result. Figures from earlier versions for
a populated destination are superseded.
