# Readers that are refused with nothing but `finding Changed`

Evidence for a later package. No product change. Base: main at e7822f24a4.

A namespace migration of LLVM's `lib/IR` with the judging engine refuses 44 of its 75 readers with rows that are all
`finding Changed`: 2,306 rows, 311 entities, 317 places. This folder has the reduced programs, the wrong twins of the same form,
and the counts.

**In short.** What differs is the set of operators that name lookup found at a template's *definition*. In the 293 entities of the
first kind the selection of every recorded instantiation is equal before and after. The same form has real wrong twins: the program's
value goes from 11 to 5. Main refuses the right ones and the wrong ones. Two conditions separate them (below), and then a second
refusal, hidden behind `Changed`, still stops all 44 readers.

## Files

| file | what |
|---|---|
| `programs.py` | all programs, right (`ok_`) and wrong (`bad_`) |
| `twins.py <work directory> [program...]` | the values before, and in a hand-written image of the whole move; needs no slip |
| `run.py <slip> <standards> <work directory> [program...]` | runs `slip migrate run`; prints what is refused and the values of the published image; `MODE` chooses the mode |
| `mutant.patch` | the switches used below, all by environment variable, off by default; applies to e7822f24a4 |
| `count.py <verify report>` | the causes that are left, with the readers of each |

Example: `MODE="--judged-control --judge-rounds 40" python3 run.py <slip> c++17,c++20,c++23 <work directory>`.
The compilers are clang 19 (`clang++-19`) and g++ 13 (`g++-13`).

## 1. The programs and their values

Before, and after a hand-written move of everything owned. C++17, 20 and 23, both compilers, equal unless noted (`twins.py`).
The programs with `_opens` have a dependency that already opens the destination namespace; their values are the same.

| program | before | after |
|---|---|---|
| `ok_ro_loses_mover`: a dependency's template computes `T(1) << (B - 1)`; an owned `operator<<`, declared above it, moves (`ADT/Bitfields.h`) | 25 | 25 |
| `ok_ro_adl`: a dependency's `show(os &, const T &)` over a type that moves; its operator is found again by the argument | 20 | 20 |
| `ok_own_loses_dep`: a template that moves loses the dependency's `operator<<` (`IR/PassManager.h`) | 7 | 7 |
| `ok_own_addr`: `decltype(&T::type)` loses the dependency's binary `operator&` (`IR/DerivedTypes.h`) | 9 | 9 |
| `ok_own_unused`, `ok_ro_unused`, `ok_gained_unused`: the templates of the twins, instantiated by no unit | 3 | 3 |
| `ok_for_own`, `ok_for_ro`: the implied `!=` of a range-for loses an operator for another type | 7 | 7 |
| `bad_ro`: the operator that moves was selected, through the definition's lookup alone; another takes over | 11 | **5** |
| `bad_own`: the same, the template moves and the dependency's operator stays | 11 | **5** |
| `bad_gained`: the dependency has the operator in the destination namespace, and the moved template finds it | 5 | **11** |
| `bad_own_*`, `bad_ro_*` with `sfinae`, `vsfinae`, `concept`, `requires`, `noexc`: the lost operator decides, and no call of it remains | 11 | **5** |
| `bad_own_sizeofx`, `bad_ro_sizeofx`: the same with `sizeof` | 11 | **8** |
| `bad_for_own`, `bad_for_ro`: the `!=` that leaves was the exact match; the other one ends the loop a step earlier | g++ 7, clang 3 | **3** |

The `concept` and `requires` programs need C++20. In the last row clang does not use the definition's lookup for a range-for, so its value
is 3 before and after. The 19 wrong twins of sections 2 and 3 are `bad_ro`,
`bad_own`, both `_opens`, `bad_gained`, the twelve of the forms, and the two of range-for. The five of section 4 (11 before, 5 after) have the wrong
instantiation in a second unit.

## 2. What main does

Main at 01ba21a98e, clang 19 and g++ 13 run each published image.

- **The 19 twins**, three standards, 57 runs a mode, 4 of which do not compile (`concept` and `requires` at C++17):

  | mode | published | all values equal | no patch or not compiling |
  |---|---|---|---|
  | ordinary | 53 | yes | 4 |
  | `--site-ladders` | 25 | yes | 32 |
  | the engine | 0 | | 57 |

  In what is published the template or the operator stays where it is. No mode published a wrong value.
- **The right programs**, the engine: all refused but `ok_gained_unused`.

## 3. The two conditions, each by a mutant

The engine, with the switches of `mutant.patch`; C++20 for the first two lines, C++17, 20 and 23 for the third.

| mutant | right, the template moves | right, the template is read-only | the 17 twins without range-for |
|---|---|---|---|
| none | refused | refused | refused |
| `SLIP_T_PREMISE`: the judges use the declared closed world for patterns (they pass `strict_patterns: true`) | published, equal values | refused | refused |
| and `SLIP_T_RO`: a template in read-only text counts too, not only one in owned text | published, equal values | published, equal values | **all refused** |

- What refuses the twins is the recorded selection of an instantiation, or the unit of the instantiation itself, not the premise.
- Why the judges are strict today: a reader needs an answer of its own while another reader does not parse. `mixed` shows the cost
  of switching the flag alone: `b.cpp` does not compile after the move, and `c.cpp` is then accepted although the premise does not
  hold yet. Nothing is published, because `b.cpp` is refused.
- **Range-for** has no site in the relaxed comparison: `range_for` in `slip_digest/src/stmt.rs` writes the set into the digest. With
  `SLIP_T_FOR` (the set is not written) `ok_for_own` and `ok_for_ro` move with 7, and `bad_for_own` and `bad_for_ro` stay refused.

## 4. The same premise, and an instantiation that nobody compares

A wording of the second condition: *the premise applies to a template definition in read-only text when every instantiation in the
database is compared by outcome.* The 17 twins stay refused under it, because in each the wrong instantiation is in a unit of the
database, where the recorded selection or the instantiated unit differs. What it lets pass is an instantiation outside the database:

| program | engine, no mutant | `SLIP_T_PREMISE` | and `SLIP_T_RO` |
|---|---|---|---|
| `bad_ro_seen`, the control: `w.cpp` has the wrong instantiation of `bad_ro` and is compared | refused | refused | refused (`w.cpp`) |
| `bad_ro_absent`: the same `w.cpp`, not in the database and under no `--owned` path | refused | refused | **published, 11 becomes 5** |
| `bad_own_absent`: the same for a template in owned text, called through an owned template of the global namespace | refused | **published, 11 becomes 5** | **published, 11 becomes 5** |
| `bad_ro_absent_owned`: `w.cpp` lies under an `--owned` path | stopped, `closure_gap` | the same | the same |
| `bad_ro_unparsed`: `w.cpp` is in the database and does not parse before the change | stopped, `fold_error` | the same | the same |

C++17, 20 and 23 for the two `_absent` programs, C++20 for the others; both compilers. In all modes of main no wrong value is published here.

So the two programs that pass both break the declaration itself: `--closed-world` says that no such unit exists. The read-only form adds no new kind of
hole to the one the owned form has. Two differences matter all the same. The failure is silent, with no compile error in `w.cpp`, since it names
nothing that moved. And of the 293 entities of section 5, 189 have no recorded instantiation in the 44 readers, so "every instantiation is
compared" is often true of none: the report could list such templates, as it lists other things that the declaration covers.
A unit that parses before the change and not after it is refused itself (`mixed`), so an engine that publishes only when no reader is refused
does not let that case pass; one that publishes with such a reader left over would.

## 5. The 44 readers of lib/IR

`slip verify` of the 44 readers on the image that the engine had judged.

| what differs | rows | places | entities |
|---|---|---|---|
| lost elements of a definition's found set, every recorded selection equal | 2,274 | 299 | 293 |
| the same in the implied operators of a range-for | 32 | 18 | 18 |

Nothing is gained anywhere. Of the 293 entities 194 are read-only templates and 99 are owned; 104 have a recorded selection in one of the 44
readers, 189 have none. 27 readers have only the first kind, 17 have a range-for too. No reader has owned templates only.

| cured so far, by mutant | accepted, of 44 | what refuses next |
|---|---|---|
| nothing | 0 | `Changed` |
| the two conditions of section 3 (299 patterns accepted) | 0 | all 44: `<order>` is indeterminate, for a skipped group |
| and the skipped groups (`SLIP_T_SKIP`) | **22** | **17** range-for; **5** `unaccounted substitution` |

- The second refusal is there today. The engine lists the indeterminate rows of a reader only when it has no other row, so `Changed` hides it.
- **The skipped groups** are `ownership/skipped-group-reads-owned-macro` at `llvm/Config/abi-breaking.h:45` (52 readers of the run) and
  `kiln/skipped-include-rows` at `llvm/Support/Alignment.h:27` (47 readers). The first is a header that the build writes: it is
  *rebuilt*, not read-only, a read-only header includes it, and it tests a macro that it defines itself. `cfg` is that form reduced (value 2): the engine and
  `--site-ladders` refuse it, the ordinary mode publishes it with 2, and `cfg_readonly`, the same with the header read-only, moves in the engine.
- **The 17**: 9 have nothing else left; 3 also have `kiln/spec-row-miss` (`Dominators`, `PassManager`, `SafepointIRVerifier`); 5 also have an
  unaccounted substitution or a derived change (`AsmWriter`, `Core`, `DiagnosticInfo`, `ModuleSummaryIndex`, `Operator`).
- **The 5**: `ConstantRangeList`, `Instruction`, `LegacyPassManager`, `LLVMRemarkStreamer`, `SSAContext`. Bindings of a base clause, a deduction,
  a partial match or an alias are unaccounted. Not reduced.

## 6. Limits

- The mutants of sections 3 and 5 were measured on a commit between 01ba21a98e and e7822f24a4 with temporary changes in the planner, those of section 4 on the head
  of #444 (7cf2acbdcc), which contains e7822f24a4. `mutant.patch` is the same change on e7822f24a4; it applies there, and was not built there.
- 22 of the 75 readers do not parse after the move, so the closed world is not complete there. The runs of section 5 use the premise all the same (`SLIP_T_SINGLE`).
- That a template in read-only text needs no further condition is supported by the refused twins and by section 5, and it is not proved.
