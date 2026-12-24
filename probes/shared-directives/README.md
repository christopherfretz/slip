# Using-directives in shared headers that two readers resolve differently

`run.py` counts them in the kept store of a finished run. It reads only the front end's records
(survey fact 21, one entry per directive and view) and the plan's list of what stays.

    SLIP=<the slip binary that wrote the store> python3 run.py [-v] <run directory>/migrate-store ...

The binary has to be the one that wrote the store: another build may refuse the shard format, and the
script then stops with "no binary reads it". Several binaries can be given, separated by colons.

One summary line per store, then one line per directive that counts (`-v`: every directive in a header
that two or more readers read):

- `form a`: the readers agree on the nominee, but only one of them has a part of it that stays
  (a dependency that keeps the old root), or only one has a part that moves.
- `form b`: two readers have different nominees.
- `form ?`: a reader of the header has no record of the directive. It nominates a namespace outside the
  source root there, or the text is skipped, or the reader has no facts. To be read by hand.

A file counts as a header unless it ends in .cpp, .cc, .cxx, .c or .C.

Control: `programs/form-a` gives `form a` 1, and `programs/form-b` gives `form ?` 1 (the second reader
finds its own nested namespace, which is not under the source root). C++17, engine, closed world.

Counted so far, closed world: lib/Support (157 readers, C++17, C++20 and C++23) has 16 directives in headers,
4 of them read by two or more readers, none resolved differently; the support closure (303 readers) has 1,
with one reader; lib/IR (75 readers) has none. Not counted: the targets whose dependency keeps the old root.
