# WP-835, run A: figures

Final. Every figure here: clang++ 19.1.7, C++17, clang level 19 from the database, libstdc++ 14.2.0-19, x86_64, closed world, destination full, 104 units, engine switch unset. Tool `b2ec22a973c5`, front end `98e0a8b98a8b`. The record is the run of tool `77a8e1db7eac`.

| | run A | the record |
|---|---|---|
| moved of owned | **228 of 861 (26.5 %)** | 159 of 861 (18.5 %) |
| published | yes; stop reason `refusal_free`, plan `complete`, judged control `published` | yes, the same reasons |
| changed files | 92 | 54 |
| `BasicTests` on the published patch: listed / passed / failed / skipped | 84 / 81 / 0 / 3 | 84 / 81 / 0 / 3 |
| plans / judgments | 16 / 34 | 16 / 35 |
| entities held / ties | 603 / 30 | 672 / 30 |
| readers accepted by verify at the last judgment | 103 of 104 (the last one is released by the comparison) | 103 of 104 |
| readers not confirmed by the second judge | 2 | 41 |
| wall time | 2:45:39 on 8 processors | 1:31:06 (1534 % CPU) |
| CPU seconds, user + system | 73,017 (71,228.52 + 1,788.86) | 83,869 |
| largest process | 5,037,000 KB | 4,893,632 KB |
| lines with `TargetInfo.h:255` or `FloatModeKind`, in the log and the second judge's rows | 0 | 49 of the 52 `stays all ...` lines, 40 of the 41 `not confirmed` lines |

- The tool is not the same in the two runs, so the difference is not proved to be the header's alone. What speaks for the header: judgments 1 to 25 have the same accepted, refused, not parsed and passed counts in both runs. They part at judgment 26, the first at which the record shows the `FloatModeKind` error: the second judge passes 103 readers here and 63 there.
- The proof: a real copy of the tree with `final.patch` applied (92 files, no offsets), all 104 units compiled again and `BasicTests` linked again, 0 errors (`basictests-after.txt`). A plain `make BasicTests` on that copy does not get so far: it first rebuilds the generator `clang-tblgen`, which is not among the 104 units, and `clang/utils/TableGen/RISCVVEmitter.cpp:31:17` fails with `use of undeclared identifier 'clang'` (`using namespace clang::RISCV;`; its header `RISCVVIntrinsicUtils.h` is changed by the patch). The record's patch changes the same header.
- The one change to the sources: `../header.diff`. With it, before any migration, all 104 units parse and `BasicTests` has 84 listed, 81 passed, 0 failed, 3 skipped (`../parse-before.txt`, `../basictests-before.txt`).
- The run had 8 job slots and not the 4 that the recipe gives for 12 GiB: the record took 83,869 s of CPU time, and 4 workers could not finish that in the time of this package (about 5.8 hours).
- Memory, one sample a minute (`memory.tsv`, bytes): container at most 12,884,787,200 with file cache, 9,533,288,448 without it; tool and workers together at most 9,719,566,336; largest worker in a sample 1,600,487,424. Nothing was killed for memory. A sample can miss a short peak.
- CPU and wall time are of `/usr/bin/time -v` around the tool. Small scripts of this measurement ran beside it.

## Files

- `holds-by-cause.tsv`, `holds-entities.tsv`, `top-causes.md`: what is held, and why.
- `judgments.tsv`: one line for each judgment; `judgments/`: its readers and every row of the rejected ones.
- `first-losses/`: judgment 34 accepted the most readers, 103 of 104. The one it did not accept, `DiagnosticTest.cpp`, has 7 rows that were not waived; the comparison of the emitted code released it. No reader of that judgment fails to compile and none is held by the second judge.
- `migrate.log` (lines over 1,200 characters cut and marked), `summary-cut.json` (long lists cut and marked), `memory.tsv`, `final.patch`.
