# Draft: a forward declaration in the destination does not switch directive edits off

**Rule today.** `decide` (`slip_reduce/src/directives.rs:142`, value from `:349`) keeps EVERY `using namespace` directive of the run
as written when any owned entity is already declared in the destination. It was written so that no such entity is found through an
added directive (WP-305). An owned file that forward-declares a dependency's class is enough. The record
(`slip_refactor/src/relocate/existing.rs`, `keys.owned(e)`) leaves such a class out only in a unit that also reads the dependency's
declaration; one unit that does not read it switches the edits off for the whole run.

**Effect.** (1) `using namespace old;` is kept although `old` is gone from the unit: "expected namespace name". (2) It gets no pair, so
a block `using namespace info;` found through it is not rooted and becomes ambiguous.

**Counted** (plan only, clang into llvm, new front-end pin, logs in this directory):

| set | directives | kept only by this rule | their edit without it | owned entities counted | with a definition in an owned file |
|---|---|---|---|---|---|
| `CharInfoTest.cpp` | 16 | 1 | 1 pair | 7 | 0 |
| four test files | 19 | 4 | 4 pairs | 13 | 0 |
| twelve units | 27 | 13 | 10 pairs, 3 retargets | 14 | 0 |

A mover AND a stayer are reached through 1, 3 and 8 of them. 15 block directives in each set (14 of them in
`CharInfo.h`); one, in `CharInfoTest.cpp`, stays unrooted behind a kept directive and becomes ambiguous.
In an existing twelve-unit run (joint tool, same rule) the first image refuses 8 of 12 readers at 9 of these 13 directives.
`CharInfoTest.cpp` alone, C++17, engine: 0 of 53 move with the rule, 52 of 53 without; one judgment, published; the image compiles
with g++-13 and clang++-19. Nothing refuses next.
**Not counted:** 104 units (stopped); the twelve run with and without the rule (cut off, no result read);
moves gained on the four, C++23 on real files, stay reasons.

**Smallest programs** (`fwd.py`, `two.py`, C++17; `namespace neu { class Ref; }` in an owned header):
definition in `dep/`, read by the unit: moves. No definition anywhere: 0 move. Definition in `dep/`, but a second unit reads only the
forward declaration: 0 move. Specialization of a dependency's template: moves. Owned class or function defined in `neu`: 0 move.

**Proposal: A, narrowed.** An owned entity counts for the rule only if an owned file DEFINES it. The existing fact gets one bit, or
the entry is not written; the fold's union needs no order. A forward declaration then never counts, with or without a definition seen.
B (root the block directive in `rows.rs`) is not enough: 12 of the 13 stand at namespace scope, and effect (1) stays. It remains a later step for owned definitions.

**Cost in right code.** Measured: none in the programs; on real files not measured. A pair can make a destination function win a call:
verify refuses it and the unit's movers stay. **Twin that must keep its end** (`cap.py`, `stays-owned`): owned `neu::g(int)` defined,
dependency's `old::g(long)`, `using namespace old; g(0)`: 1 mover today, 0 with the rule removed, never a wrong value.
**Open:** an owned function only DECLARED in the destination can win a call too. A dependency's functions already can, unguarded.
**Order:** after the pin move (WP-802). Tests: the programs above at C++17, 20 and 23, both modes, one store/shard round trip.
