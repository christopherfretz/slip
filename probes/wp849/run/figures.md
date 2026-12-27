# WP-849, the run with the reach rule on: figures

Final, the run ended by itself. Every figure here: clang++ 19.1.7, C++17, clang level 19 from the database, libstdc++ 14.2.0-19, x86_64, closed world, destination full, 104 units, `SLIP_TRIAL_REACH_HOLDS=1`, engine switch unset. Tool `4fc755bada57`, front end `98e0a8b98a8b`. Run A is `probes/wp835/a/` (tool `b2ec22a973c5`), the record is the run of tool `77a8e1db7eac`.

| | this run | run A | the record |
|---|---|---|---|
| moved of owned | **333 of 861 (38.7 %)** | 228 of 861 (26.5 %) | 159 of 861 (18.5 %) |
| published | yes; stop reason `refusal_free`, plan `complete`, judged control `published` | yes, the same reasons | yes, the same reasons |
| changed files | 141 | 92 | 54 |
| `BasicTests` on the published patch: listed / passed / failed / skipped | 84 / 81 / 0 / 3 | 84 / 81 / 0 / 3 | 84 / 81 / 0 / 3 |
| plans / judgments | 11 / 24 | 16 / 34 | 16 / 35 |
| entities held / ties | 499 / 29 | 603 / 30 | 672 / 30 |
| held by the rule (`reach`) | 9: 6 in plan 4, 3 in plan 8 | no such rule | no such rule |
| readers accepted by verify at the last judgment | 103 of 104 (the last one is released by the comparison) | 103 of 104 | 103 of 104 |
| readers not confirmed by the second judge | 2 | 2 | 41 |
| wall time | 1:49:54 on 8 processors | 2:45:39 on 8 processors | 1:31:06 (1534 % CPU) |
| CPU seconds, user + system | 48,560 (47,373.27 + 1,186.52) | 73,017 | 83,869 |
| largest process | 3,331,708 KB | 5,037,000 KB | 4,893,632 KB |

## How to read 333 beside 228

**Two things changed since run A, the rule and the second source change (`CCs` -> `ccs`). The 105 more are not the rule's gain, and most of them go with the source change.** Matched by key, the entities that run A held:

| held in run A by | entities | here |
|---|---|---|
| `Targets.cpp`, first symbol `addCygMingDefines...CCs` | 203 | 176 not held; 27 held by the second judge's two readers (cause 1 of `top-causes.md`) |
| `TokenLexer.cpp`, operators of `SourceLocation` | 371 | 2 not held; **365 held by the second judge's two readers**; 4 held by `reach` |
| all else | 29 | 6 not held; 23 held |

80 entities are held here and were not in run A: 55 for `OpenMPKinds.cpp`, 19 for the second judge's two readers, 3 by `reach`, 3 named by a rejection. The key of an entity in an unnamed namespace is not the same in the two trees, so a few of the last ones (`OpenCLVersionID`, `isOpenCLVersionContainedInMask`, `encodeOpenCLVersion`) are counted once as released and once as new.

A run with one of the two changes alone was not made, so what each gives alone is not measured.

- The run's own line for the rule: `found only through what stays: <n> stay, <m> fold(s)`, printed for each judged stay, and only when the switch is on. It reads `6 stay, 2 fold(s)` once and `3 stay, 2 fold(s)` once, else `0 stay, 1 fold(s)`. The log has no line that calls the run a trial and names the switch.
- The rule does not see one function that it should: `missed-by-the-rule.md`.
- The proof: a real copy of the tree with `final.patch` applied (141 files), all 104 units compiled again and `BasicTests` linked again, 0 errors (`basictests-after.txt`; `_ZN5clang` symbols in the binary: 2048 before, 865 after). As in run A the generator tools were not built again. A first call of the proof ran before `final.patch` existed and so tested the tree without it; it is not counted, and `proof.sh` now stops when the patch does not apply.
- The two changes to the sources: `../source-changes.diff`. With them, before any migration, all 104 units parse and `BasicTests` has 84 listed, 81 passed, 0 failed, 3 skipped.
- 8 job slots, as in run A, not the 4 that the recipe gives for 12 GiB.
- Memory, one sample a minute (`memory.tsv`, bytes): container at most 12,884,877,312 with file cache, 9,318,232,064 without it; tool and workers together at most 9,517,051,904; largest worker in a sample 1,580,027,904. Nothing was killed for memory. A sample can miss a short peak.
- CPU and wall time are of `/usr/bin/time -v` around the tool. Small scripts of this measurement ran beside it.

## Files

- `holds-by-cause.tsv`, `holds-entities.tsv`, `top-causes.md`: what is held, and why.
- `judgments.tsv`: one line for each judgment; `judgments/`: its readers and every row of the rejected ones.
- `first-losses/`: judgment 24 accepted the most readers, 103 of 104. The one it did not accept, `Targets/RISCV.cpp`, has no compile error; its rows are in the file, and the comparison of the emitted code released it.
- `migrate.log` (lines over 1,200 characters cut and marked), `summary-cut.json` (long lists cut and marked), `memory.tsv`, `final.patch`, `basictests-after.txt`. In `final.patch` the part of `Targets/OSTargets.h` has no context lines; the patch as the tool wrote it gives the same 141 files, byte for byte, and is the one that the proof applied.
