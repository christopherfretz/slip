# WP-835, run A: figures

NOT FINAL: the run is still going. `judgments.tsv` has a line for each judgment so far.

- Tool `b2ec22a973c5`, front end `98e0a8b98a8b`, engine switch unset.
- x86_64, clang++ 19.1.7, C++17, level 19 from the database, libstdc++ 14.2.0-19, closed world, destination full, 104 units.
- The one change to the sources: `../header.diff`. With it, before any migration, all 104 units parse and `BasicTests` has 84 tests listed, 81 passed, 0 failed, 3 skipped (`../parse-before.txt`, `../basictests-before.txt`).
- The run has 8 job slots and not the 4 that the recipe gives for 12 GiB: the run of record took 83,869 s of CPU time, and 4 workers could not finish that in the time of this package. `memory.tsv` has a sample for each minute, in bytes; `largest_worker` is the largest seen in that minute.
