# 287r: K7 clang proof after the round-4 stop. Design

Written 2026-12-05 06:49 EST, against PR #117 head `86f2ee88e` and main `4b2211691`.
Probes are in the sibling directory `287r-probes/` (a subset; the full set stayed in the coordinator workspace); measured numbers are in `287r-probes/cost.txt`.

## Decision in one paragraph

The cohort form cannot be closed, so it goes. The proof becomes **one clang process per (fixture, mode)**, spawned from the Rust test, with the verdict taken only from that process's exit status and its own stderr. `prove-clang.sh` and every poison, guard, dump and input limit are deleted. This is the only form I found that is as strong as per-cell by construction, and it is also the cheapest such form: 913 fixtures × 4 modes cost about **58 CPU s** locally (15 s wall on 4 threads) against 4.7 CPU s for #117's cohort run. That is about 12× the cohort and well over the 1.5× line. The cost is the dynamic loader (11.7 ms per clang start), not the compile, and it needs the operator's acceptance as a recorded exception. #117 lands reduced to its sound half (host cut, inventory counts, WP-267 reword); the proof harness is a new package.

## 1. Root cause

**The class is "the fixtures are one program", and it is open-ended.** C++ defines no boundary inside a translation unit. Everything an earlier fixture does is, by the language's design, visible to a later one. The four review rounds enumerated one corner of that (preprocessor state). The state that crosses falls in four layers, and only the first was ever in scope of the guards:

| Layer | What crosses | Evidence |
|---|---|---|
| Preprocessor | macro definitions, the macro stack, `__COUNTER__`, `#pragma once`/`#import` file state, `__has_include` results | rounds 0–3 |
| Diagnostics engine | `#pragma clang diagnostic` mappings, fatal-error state, error limits | r3 FU-1d; `287r-probes/cc1-multi` |
| Semantics | pragma stacks (`clang attribute`, `pack`, FP), **declarations**, the typo-correction corpus | FR4 stop; the new `scope-escape` probe; the script's own `ours_class_qualifier_mx` exception |
| The judge | which fixture a diagnostic belongs to, decided from the presumed file name | the new `forged-verdict` probe |

Two new shapes took minutes to find, and neither uses preprocessor state. Both pass #117's cohort ("proved 2 changed bindings") while the subject fixture fails alone (`287r-probes/cross-state/`, `287r-probes/isolation/result.md`):

- **`scope-escape`.** A1 closes the harness namespace with `}`, declares `template <class T> using k7_leaked_alias = typename T::X;` at global scope and reopens a namespace. A2 uses `::k7_leaked_alias<T>`. No poison can close this: the leak is an ordinary declaration.
- **`forged-verdict`.** A1 proves nothing (its primary template has `v`, with no partial specialisation). A2 has its own real binding error and adds `#line 12 "Probe-A1/proof.h"` plus a failing `static_assert` with the message "binds Base::X" under `PROOF && B`. The awk judge credits A1 with a proof it never produced.

**Why enumeration cannot converge:**
- The set of stateful pragmas and extensions belongs to clang and grows with every release.
- Each poison also shrinks the fixture language (`push_macro`, `pop_macro`, then `__COUNTER__`, `import`, `diagnostic` as reserved identifiers).
- The guard machinery is already the largest piece of logic in the proof, and it is what took the binary to 1.53×.
- The namespace wrapper is itself a shape change. WP-287's own scope item 3 forbids that for `head_coverage` ("Do not batch cells into one TU: that changes the shapes").

So the answer to "is the cohort-as-one-TU form unfixable in principle" is yes. A cohort check can be made as strong as per-cell only by proving, for every fixture, that its translation unit is the same with and without company, and the only total oracle for that is compiling it alone.

## 2. The design

### Form
For each fixture and each of the four modes, the test spawns:

```
clang++-19 -std=c++20 -fsyntax-only -fno-crash-diagnostics -ferror-limit=0
    -ftemplate-backtrace-limit=1 -fno-caret-diagnostics -fno-color-diagnostics
    -fno-diagnostics-show-option -include proof.h [-DPROOF] [-DB] main.cpp
```

- **Working directory:** the fixture's own directory, staged at `<work root>/<token>/<name>/`. The token is 128 bits drawn at run time (`std::hash::RandomState`, no new dependency), one per fixture. The directory holds `main.cpp`, `proof.h` and that fixture's headers, and nothing else.
- **Environment:** cleared, then `PATH` and `LC_ALL=C`.
- **Spawner:** the Rust test, with `std::process::Command` and a scoped thread pool sized from `RUST_TEST_THREADS` (capped at 8). There is no shell and no awk.
- **No wrapper file:** `main.cpp` is the main file and `-include proof.h` supplies the prologue. There is no namespace, no `#undef` list, no entry marker.
- **Judge, per process, from that process's facts only:**
  - A, B, PROOF: exit status 0.
  - PROOF+B: exit status exactly 1, no `fatal error` line, and exactly one stderr line matching `proof.h:<l>:<c>: error: static assertion failed … binds Base::X`. This is #117's rule, now applied to one process's pipe.
  - Modes of one fixture stop at the first failing mode; the report names fixture, mode and clang's first error line.
- `-Werror=macro-redefined` goes away: it existed only to make boundary guards bite.
- The `ours_class_qualifier_mx` own-cohort exception goes away; the fixture proves on its own (verified).

### Closure argument: why nothing can cross
1. **Address space.** Each (fixture, mode) is its own OS process. All preprocessor, diagnostic and semantic state lives in that process's memory and dies with it. This covers every layer of the table above, including kinds of state nobody has listed.
2. **File system.** `-fsyntax-only` writes no output, C++ mode has no implicit module cache, and `-fno-crash-diagnostics` stops crash reproducers. So no compile leaves a file. The inputs are written before the fixture's first process starts and are never modified.
3. **Inputs.** A fixture's bytes are fixed at commit time and the staging token is drawn at run time, so no fixture can name another fixture's directory. `../Leak-A2/once.h` does not exist for A1. The inputs of a cell are its own directory plus the toolchain.
4. **Verdict.** Exit status and the stderr pipe belong to one process. Nothing a fixture prints can be attributed to another fixture, because no reader ever sees two fixtures' output together.

None of the four steps names a kind of state. A fixture can still lie about itself (forge its own binding error with `#line`); that is equally true of any per-cell check and is not a batching defect.

### Candidates, confirmed or rejected

| Candidate | Result | Reason |
|---|---|---|
| One process per (fixture, mode) | **chosen** | closed by the argument above; 913 × 4 prove, 0 refused |
| `clang++ -fsyntax-only a.cpp b.cpp …`, or a response file | rejected | the driver runs one cc1 child per input, serially: 13.8–14.6 CPU s per mode, the same total. It also merges exit statuses and stderr, so attribution goes back to text |
| One `clang -cc1` process with many inputs | rejected on evidence | 0.8–1.0 CPU s per mode, but the diagnostics engine is shared: A1's `#pragma clang diagnostic ignored` silences A2's error, and after A1's fatal error A2 is not diagnosed at all (`287r-probes/cc1-multi/run.py`) |
| Precompiled shared baseline | rejected | nothing to precompile. `clang++-19 --version` alone is 11.7 ms of the 15.9 ms per cell: 557,619 relative relocations per start |
| libclang loaded once, `fork` per cell | rejected for now | closed (separate address spaces), but only 2.5× cheaper (23.6 CPU s), and it makes libclang, not `clang++-19`, the oracle, through Python `fork` or unsafe FFI |
| Reuse of earlier results keyed on input bytes | rejected for the gate | its soundness rests on listing every input of a clang process, which is the kind of argument this revisit removes |
| Keep the cohort, add poisons | rejected | section 1 |

### Cost

All figures are local, same host, same 913 inputs, CPU as user+sys with children.

| Form | CPU s | Wall s |
|---|---:|---:|
| #117 cohort script, whole run | 4.65–4.69 | 4.6 |
| Per-cell, 4 workers (three runs) | 56.3, 59.4, 60.1 | 14.6–15.6 |
| Per-cell, 8 workers (one run, host loaded) | 71.5 | 9.7 |

- **Against #117's cohort run:** about 12.5×.
- **Against main's binary** (3.4–4.9 CPU s in the reviews): about 12–17×. Main proves 1,173 fixtures; at that count per-cell would be about 75 CPU s, so the host cut should land first.
- **Whole binary after the change:** about 62 CPU s, with the isolation rows adding 150–200 processes.
- **Hosted (estimate, not measured):** the runner is `ubuntu-24.04-arm` with 4 test threads, and the cohort binary takes 7.6 s wall there against 4.7 s here. That scales to about 95 CPU s and 25 s wall, on a job of 12–18 minutes.
- **It agrees with history:** WP-276 measured 63.54 CPU s for its first, per-cell implementation before batching.

Main's 3.4 s was the price of a weaker check, so the 1.5× comparison is not like for like. The cost is linear and predictable: about 63 ms CPU per fixture. Levers that keep the closure, none of them in this plan:
- a statically linked clang 19.1.7 in the sandbox and hosted images, which removes most of the loader cost (not measured);
- the size of the crossed matrix, which is WP-267's decision;
- the libclang fork form above.

## 3. What of #117 survives

**#117 lands reworked, reduced to its sound half.** On its branch, `prove-clang.sh` and `k7_partial_clang.rs` go back to main's text, apart from the crossed count (1,115 → 855). The proof harness is replaced by a new package (WP-B below), not patched.

**Carried over:**
- `hosts.rs`: 7 representative derived hosts, 210 cells, the literal rows, and `k7_derived_host_sources_match_their_names`.
- `head_coverage.rs`: the exact inventory (70 = 55 + 11 + 4, names matched against disk).
- The 855 / 58 count assertions.
- The WP-267.md reword (r3 SF-2), which #117 still lacks.
- WP-287.md's handback for the above: the removed-host table, and the N-3, dropped-representative and host-swap mutants.

**Deleted (in WP-B, with the script):**
- the cohort writer, the namespace wrapper, the `fixture_macros` reset list, entry markers, `cohort_size`;
- `#pragma GCC poison` and the "Proof input limits" section;
- the `-E -dD` candidate dump, the empty-TU baseline and preamble dumps, the boundary guards, the end-state `-dM` comparison;
- the awk diagnostic judge and the `mv` of `cohort-unguarded.cpp`;
- the planned `-MD` input limit of fix round 4.

**Findings map.** "Row" means a row of the permanent test `clang_proof_verdict_does_not_depend_on_company` (WP-B): the finding's exact fixture pair, where the subject's verdict listed with the other fixture must equal its verdict listed alone and equal the row's literal. "Obsolete" means the code the finding was about no longer exists.

| Finding | Disposition |
|---|---|
| WP-276 SF-2: B4 and B4u (exact reviewer files and hashes) | rows |
| R0 SF-1: push/pop, unprotected, `_Pragma`, protected `MX` | 3 rows |
| R0 SF-2: `NtInTmpl` shape dropped | carried: the host source test in #117 |
| R0 N-1: raw string hides `#undef` | row. The reader it fooled is gone |
| R0 N-2: handback wording on `NestedPartialVarOut` | carried in WP-287.md |
| R0 N-3: dropped representative dies only on the count | carried: the host source test |
| R0 N-4, R1 N-2: the awk `END` check has no test | obsolete: no region reader |
| R1 SF-1: macro expansion forges `#undef` | row |
| R1: the 9 stack variants, plus paste and conditional header | rows. The balanced in-fixture stack becomes a positive row (it now proves) |
| R1 N-1, R3 SF-2: WP-267.md stale | carried: the reword lands with #117 |
| R1 N-3: host test runs in two binaries | open note, unchanged |
| R2 SF-1: baseline function-like, baseline value, `__FILE_NAME__`, command-line `B` | 4 rows |
| R2 SF-2, R3 SF-1: CPU over 1.5× | superseded by the cost ruling in section 2 |
| R2 N-1: mutants m9, m11 | obsolete: the guard and dump are deleted |
| R2 N-2: forged `#define defined` refuses falsely | positive row: text in a raw string is only text |
| R3 FU-1 a–d: `__COUNTER__`, `#pragma once`, `#import`, diagnostic pragma | 4 rows. For b and c, A1 is also a subject: it must fail with "file not found" |
| R3 FU-2: dump and compile see different files | row. There is one run and no harness file |
| R3 N-1: mutants not replayable | rule kept: every WP-B mutant records exact text and SHA-256 |
| R3 N-2: mutant o3, the `undef-restored` variant | row. The mutated code is deleted |
| R3 N-3: notes for #111's port | revised: one clang invocation site to route through `oracle` |
| FR4 table, all 11 variants | 11 rows with their alone-verdict as the literal. `attribute push`/`pop` is the stop's repro |
| New: `scope-escape`, `forged-verdict` | 2 rows |
| New: a fixture with a fatal error next to a valid one | row: the valid fixture still proves |
| Existing positive controls (strings naming `push_macro`, local `#undef`) | positive rows; nothing is reserved any more |

Twelve of these shapes already ran through the prototype (`287r-probes/isolation/result.md`): the subject's verdict is identical with and without company in every one, where the cohort passes six of them.

## 4. Plan

Neither package is trusted base. Each gets an Opus review.

**WP-287, reduced (S, mechanical). Lands first.**
- Revert the proof script and test on #117's branch to main's text, keep the 855 count, add the WP-267.md reword, and trim WP-287.md to the surviving handback.
- Scope item 1 (B4u) moves to WP-B by name.
- Re-check: light. Its content was closed in re-checks 1 and 3; re-run the N-3, dropped-representative and host-swap mutants.
- Effect: `head_coverage` at about 0.74× main. `k7_partial_clang` should fall below main (main's script over 913 inputs, not 1,173); not measured.

**WP-B, "K7 clang proof: one process per cell" (S to M). After WP-287.**
- Rewrite `k7_partial_clang.rs` with the harness above; delete `prove-clang.sh`.
- Tests:
  - the 855 + 58 proof;
  - the company-independence table with every row above;
  - the positive rows.
- Mutants, each with exact text and SHA-256 before, mutated and restored:
  - two fixtures compiled in one clang process;
  - fixtures staged under a predictable shared directory;
  - the judge reading a shared log;
  - PROOF+B accepting an exit other than 1;
  - a dropped mode;
  - the binding-line count removed.
- Handback: CPU against main, back to back, and the hosted wall time of the binary.
- `287r-probes/per_cell.py` is the reference prototype, not code to port line by line. It does not yet pass `-fno-crash-diagnostics` or clear the environment; WP-B adds both.

**Stops that send it back to design, not to a fix round:**
- any fixture whose verdict differs with and without company;
- any reason to put two fixtures, or two modes, in one clang process or one generated file;
- any reader of clang output beyond the one line match on a single process's stderr;
- any proposal to skip or reuse proofs;
- cost: local CPU over 90 s or hosted wall over 60 s for the binary. That goes to the operator with the levers of section 2.

## Probes

- `cost.txt`: every measurement quoted here.
- `per_cell.py`: the prototype; proves all 913 fixtures in 3,652 processes.
- `isolation/run.py`, `isolation/result.md`: cohort against per-cell on 12 leak shapes.
- `cross-state/`: the two new cohort leaks.
- `cc1-multi/run.py`: the single-cc1 leak evidence.
- `zygote.py`, `floor.py`, `cpu.py`: cost probes.
- `dump/`: materialises the 913 inputs without building Slip.

`dump/dump.rs`, `cross-state/run.sh` and the `isolation` runner take paths into a checkout of `86f2ee88e`; they were not copied here.

## Summary of decisions

1. **Root cause:** a cohort makes the fixtures one program. State crosses in the preprocessor, the diagnostics engine, semantics and the judge. The set is open, so enumeration cannot close it. Two new non-preprocessor leaks confirm it.
2. **Design:** one clang process per (fixture, mode), spawned from Rust, each fixture staged alone under a run-time token, verdict from that process's exit status and stderr only.
3. **Cost:** about 58 CPU s against 4.7 (12×), 15 s wall on 4 threads; an estimated 25 s wall hosted. No cheaper closed form exists with this clang. It needs the operator's acceptance as a recorded exception.
4. **#117:** lands reduced (host cut, inventory, WP-267 reword). All poisons, guards, dumps and input limits are deleted with the script in a new package, WP-B.
5. **Findings:** every one maps to a row of one company-independence test, a carried test, or deleted code.
6. **Stops:** any verdict that depends on company, any shared process or file, any proof reuse, or cost past 90 CPU s local or 60 s wall hosted returns to design or to the operator.
