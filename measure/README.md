# Corpus measurement: `ir-small` and `adt` (LLVM 19.1.7, `llvm -> mason`)

Two new corpus targets of the breadth plan, measured once each with no
change to Slip. Measurement only: nothing here is a fix.

- Slip: `de708d120b9865176c3f9bbaaafdbe6f098f45b6` (main)
- Kiln (Slip's pin): `90da59ff08ad54fbf176544dcca18006ec040006`
- Corpus: LLVM 19.1.7, the `llvm` corpus row (configure + generate, no compile)
- Date: 2026-12-11

## Method

**Closures.** A target's selection is the union of the link closures of its
test binaries: every CMake target the binary depends on, transitively, and
every source those targets compile. `closure.py` computes it from the corpus
build tree's `CMakeFiles/Makefile2` (each `<target>/all: <dep>/all` edge, which
is the same target-level dependency set CMake's file API reports as
`dependencies`) and `compile_commands.json` (each entry's `output` names its
target's `.dir`). Paths are relative to the corpus root (`src/...`).

Check: the method gives SupportTests a closure of **297** units, the number
`cargo xtask corpus support-tests` reads from the file API. `ir-small`
(AsmParserTests + SandboxIRTests + RemarksTests) gives **315** units over 23
targets; `adt` (ADTTests) gives **268** over 11. Both match the design's
counts. The closures include the tablegen tools the test binaries depend on
(`llvm-min-tblgen`, `obj.LLVMTableGenBasic`, `LLVMTableGen`), as SupportTests'
does.

**Exclusion.** `src/third-party/unittest/googletest/src/gtest-all.cc` is in both
closures (`units.txt` lists it) and was kept out of both runs, as
`support-tests` keeps it out (its `EXCLUDED` list at this commit: a missing
Kiln record refuses the whole plan). The runs cover **314** and **267** units.

**Run.** For each target, one run of

```text
cargo xtask corpus migrate llvm --from llvm --to mason -j 6 --keep \
  --owned src/llvm --owned src/third-party/unittest \
  --only <corpus>/<unit> ...      # one per selected unit, absolute path
```

`--owned` is the design's ownership for every LLVM target (the curve's
`src/llvm` plus LLVM's googletest copy), as `support-tests` passes it;
`--rebuilt` is the default (`build`). Every `--only` value was checked to match
exactly one file of the compilation database (the match is a substring of the
unit's main path). Default `--max-rounds` (8). Absolute corpus paths are
stripped from the published files.

## Files

- `ir-small/result.json`, `adt/result.json`: the run's result file
  (`bench/results/llvm.migrate.llvm-mason.json`).
- `ir-small/history-line.json`, `adt/history-line.json`: the run's history
  line (pins, floor, stay seeds, top causes).
- `ir-small/units.txt`, `adt/units.txt`: the closures (315, 268).
- `ir-small/pins-explain.6`: the final round's pin explanation from the kept
  migrate store. (`adt`'s final round, refusal-free, writes an empty one.)
- `closure.py`: the closure computation.

## `ir-small` (AsmParserTests, SandboxIRTests, RemarksTests)

- Units: 315 in the closure, 314 run.
- Rounds: 6. Stop reason: **`pin_none`**. Plan state: **refused** (0 files
  changed; nothing reached clang or verify).
- Outcomes: verified 0, verified-by-outcome 0, unchanged 13, indeterminate 0,
  refused 299, frozen 2, verify_rejected 0, clang_rejected 0, broken 0,
  **wrong 0** (wrong-by-outcome 0).
- Refusal causes (per unit): `contested` 238, `edit_set_refused:spell_rejected`
  58, `declarator_placement_unknown` 2, `directive_visibility_unknown` 1.
  By the final round's reasons: 295 units name `edit_set_refused:spell_rejected`,
  `MsgPackReader.cpp` names `spell_rejected`, `SafepointIRVerifier.cpp` names
  `crossing`, 2 name none. The six floor sites below refuse the whole edit
  set, so every unit with edits is refused.
  The `contested` label is the unit's first-round cause; round 6 has no
  contested site.
- Frozen (2): `lib/IR/PassManager.cpp` (h_violation, broken basis RQ-1:
  `llvm::InnerAnalysisManagerProxy`, `llvm::OuterAnalysisManagerProxy`) and
  `lib/IR/PassTimingInfo.cpp` (h_violation, broken basis RQ-1:
  `llvm::detail::UniqueFunctionBase`).
- Pins: 1767 added (budget 90, over budget), by round 1227 / 452 / 73 / 12 / 3
  / 0; pins per use 1004 / 262 / 49 / 10 / 3 / 0. Movers 2195, stayers 5449
  (round 1: 4472 movers). Macro-held 267.
- Floor (final round's refused sites with no pin): **6 sites in 2 files**:
  - `spell_rejected` 5: `lib/BinaryFormat/MsgPackReader.cpp`, the five
    `endian::read<T, Endianness>(Current)` calls (lines 189, 199, ...); no pin,
    `none=units_stay`.
  - `crossing` 1, macro: `lib/IR/SafepointIRVerifier.cpp:249`,
    `INITIALIZE_PASS_DEPENDENCY(DominatorTreeWrapperPass)`; `none=units_stay`.
  - `macro_body` 0, `contested` 0 in the final round.
- Round 1 refused sites by reason: rebuilt 9508, spell_rejected 3644,
  contested 236, declarator_placement_unknown 124, crossing 57, pasted 56,
  tag_declares 45, stay_not_honoured 37, found_split 8, unnamed_view 7,
  macro_body 5, directive_visibility_unknown 4.
- Stay seeds (final): S6 2654, PhysicalFriend 1082, S7 737, S4 730, S2 337,
  S8 63, S1g 21.
- Cost: 1202 s wall (survey 153 s, plan 917 s); peak RSS 0.60 GB max,
  2.2 GB summed.

## `adt` (ADTTests)

- Units: 268 in the closure, 267 run.
- Rounds: 6. Stop reason: **`refusal_free`**. Plan state: partial (411 files
  changed; 255 units judged by clang and verify).
- Outcomes: verified 8, verified-by-outcome 138, unchanged 12,
  indeterminate 100, refused 0, frozen 0, verify_rejected 9,
  clang_rejected 0, broken 0, **wrong 0** (wrong-by-outcome 0).
- Refusal causes: none (0 refused units). Non-verified causes: `mismatch`
  for all 9 verify_rejected and all 100 indeterminate units.
- The verify findings that are not `derived_indeterminate` (29823 of the
  29840 finding groups are): 14 `derived_changed`, 1 `changed`, 1 `removed`,
  1 `added`, in the 9 rejected units:
  - `unittests/ADT/HashingTest.cpp`: bindings in `HashBuilder<...>::HasAddHashT<...>`
    aliases and their `detector` matches, `is_detected::<operands>`;
  - `std::enable_if_t<false, ...>` alias bindings:
    `utils/TableGen/IntrinsicEmitter.cpp`, `unittests/ADT/ConcurrentHashtableTest.cpp`,
    `lib/Testing/Support/Error.cpp`;
  - deduction of the `raw_ostream` `operator<<` template (`enable_if<!is_reference_v<OStream> ...>`):
    `utils/TableGen/IntrinsicEmitter.cpp`, `unittests/ADT/SparseMultiSetTest.cpp`;
  - `llvm::detail::ValueOfRange<...>` alias bindings:
    `utils/TableGen/DirectiveEmitter.cpp`;
  - `changed` body of `StrongIntTest_Operations_Test::TestBody()`:
    `unittests/ADT/SequenceTest.cpp`;
  - `removed`/`added` the `using namespace llvm` directive in an anonymous
    namespace: `unittests/ADT/PriorityWorklistTest.cpp`;
  - `utils/TableGen/Basic/CodeGenIntrinsics.cpp`: the same two
    `IntrinsicEmitter.cpp` groups (`enable_if_t<false, int &&>` and the
    `operator<<` deduction), each seen by 2 observers.
- Pins: 1251 added (budget 50, over budget), by round 920 / 256 / 58 / 14 / 3
  / 0; pins per use 650 / 139 / 31 / 10 / 3 / 0. Movers 908, stayers 3707
  (round 1: 2470 movers). Macro-held 206.
- Floor: **0 sites** (crossing 0, macro_body 0, contested 0, spell_rejected 0).
- Round 1 refused sites by reason: spell_rejected 1576,
  declarator_placement_unknown 74, stay_not_honoured 27, tag_declares 12,
  contested 9, unnamed_view 7, directive_visibility_unknown 5, macro_body 5,
  found_split 4.
- Stay seeds (final): S6 1993, PhysicalFriend 693, S7 630, S4 507, S2 90,
  S8 19, S1g 2.
- Cost: 1091 s wall (survey 114 s, plan 652 s, clang 20 s, verify 286 s);
  peak RSS 0.50 GB max, 1.9 GB summed.
