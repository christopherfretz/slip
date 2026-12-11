# Breadth plan: the same migration in many more places (2026-12-10)

Design answer to the maintainer's direction of 23:20-23:22 ET 12-10: once the
SupportTests bar is met (checkpoint -128), build confidence in the migration as a
primitive before adding functionality. Two axes in parallel: (1) more of LLVM,
(2) other migration shapes on the same code. Axis 3 (other codebases) is a note
only (§9). Nothing here was built or run; sizes marked *measured* come from the
corpus build tree (`build/CMakeFiles/Makefile2`, `compile_commands.json`) and from
`bench/results` of main `f727abc06`; everything else is an *estimate*.

## 0. Summary for the maintainer (plain words)

1. **Targets are test-binary closures, not directories.** A target is "one or more
   LLVM gtest binaries plus everything they build", as SupportTests was. A slice
   such as `--only llvm/lib/IR/` cannot be built or tested, and it manufactures
   stayers (what is defined outside the slice stays, rule S2). The slice stays as
   a cheap diagnostic line; the lib/IR *target* is the closure of AsmParserTests +
   SandboxIRTests + RemarksTests (315 units, 75 of them lib/IR). IRTests itself
   links `Passes` and drags in 1326 units: step A7, not step 1.
2. **Axis 1 ladder** (§3): 297 -> 268 -> 315 -> 385 -> 661 -> 694 -> 1041 -> 1404
   -> 1969 units; all 69 LLVM unit-test binaries together are 2469.
3. **Axis 2's first four shapes need no new product code** (§4). The policy file
   already says `stay <entity>` and `stay <namespace>::*`; the ownership flags
   already say "a dependency / a dependent that is not edited". The gaps are in
   the harness: `corpus migrate` passes no policy file and the test runner is
   hard-wired to SupportTests. One language addition, `only <namespace>::*`, is
   needed for "move just `llvm::sys`". The non-root rename is accepted by the rule
   parser but has no positive end-to-end test; it gets fixtures first.
4. **The curve hides how much actually moved.** lib/Support starts with 1664
   movers and ends with 912; 568 pins keep the rest in `llvm`. Correct and
   verified, but already a partial move. Every target line prints `moved %`:
   reported, not gated, in this phase.
5. **Expected ceiling:** generated tblgen code is never edited, so what it names
   stays. From A4 on `moved %` will fall hard. That is a result, and the trigger
   for the next functionality decision (derived edits, design 09 §10).
6. **Stop rules** (§6.3) keep landings first: one target in bring-up per axis, at
   most 6 open breadth fix packages, `wrong` > 0 stops widening, a target blocked
   only by Kiln is parked and the next opens. Decisions asked: §10.

## 1. What exists today (read from spec/ and crates/)

| Area | Today | Source |
|---|---|---|
| Rule | one `--from a::b` / `--to c::d` per run. Root rename works. A multi-component `--from` is accepted only when `--to` has the same parent and one new last component (`p::legacy -> p::acme`). `legacy -> acme::v2` is refused `to_tail`. A different parent (`llvm::sys -> mason::sys`) passes the fold and then fails in `plan_blocks` with a plain string error | `slip_model/src/migrate.rs:122`, `slip_reduce/src/fold.rs:1099`, `slip_refactor/src/relocate/blocks.rs:600-624` |
| Policy file | three directives: `stay <entity or @unit-id>`, `stay <ns>::*` (every entity under the prefix, nested namespaces included), `moves <entity>` (overrides S2 only), `adl-hook <name>`. `moves <ns>::*` is a parse error. No allow-list form | `spec/migrate.md` §4.2, §7; `fold.rs:3480-3600` |
| Ownership | `--owned`, `--readonly`, `--rebuilt`, longest entry wins, so a read-only directory inside an owned tree works | `spec/edits.md` §2.1 |
| Stayers in verify | the run declares one namespace rule plus `kept` (one key per stayer or its cover). Verify proves each kept key `held` (its own unmapped key) and flags a stayer that moved as `via` (stale observer) | `spec/verify.md` §2.3, §9.2 |
| `slip migrate run` | takes `--policy`, several `--db`, `--owned/--readonly/--rebuilt`, `--unlisted-readonly` | `slip_cli/src/args.rs:1444` |
| `corpus migrate` | no `--policy`. One result file per (corpus, from, to): the lib/IR slice overwrites lib/Support's. One history file; the plot draws one series whatever the selection | `xtask/src/corpus/migrate.rs:407-443, 527-538`, `migrate_plot.rs` |
| `corpus support-tests` | constants `TARGET = "SupportTests"`, `OWNED`, `EXCLUDED`, `CURVE_ONLY`; baseline rebuilt on every run; selection by `--only <absolute path>` substrings | `xtask/src/corpus/support_tests.rs:54-80` |
| Curve history | `scripts/curve.sh` and `curve-slice.sh` restore the history file after the run; the curve lives in HANDOFF text only | `scripts/curve.sh` last line |
| Fixtures | `tests/transform/migrate/`: 224 cases, all `--from legacy --to acme`. Nested `--from` appears only in 5 refusal/guard tests (`relocate_refusals.rs:578, 1672, 7785`, `relocate_wraps_w1.rs:377`, `wp254_own_g/cases.rs:1357`) | grep |

Numbers of the current bar (main `f727abc06`, lib/Support, 151 units, `-j 8`):
7.4 min wall (survey 41 s, plan 207 s over 5 rounds, clang 7 s, verify 100 s),
worker RSS sum 2.55 GB, largest worker 0.32 GB, coordinator 0.35 GB. Movers 1664
in round 1, 912 in round 5; pins 568; wraps 669. lib/IR slice (75 units, plan
only): about 6.5 min, largest worker 0.42 GB, so an IR-class unit costs about
2.5-3 times a Support unit.

## 2. The bar and the line every target prints

**The bar** (same for every target, both axes):

1. plan refusal-free within `--max-rounds 8` (`plan_state` complete; `partial`
   only with every frozen unit named in the registry with a removal condition);
2. apply: `final.patch` applies to a fresh copy of the sources;
3. the migrated tree builds every unit of the closure with clang 19 (no unit
   without an object file);
4. every test binary of the target runs, and every test has the same outcome as
   in the baseline (per test id; baseline flakes excluded, as WP-364 does);
5. verify: every changed unit is `verified` or `verified_by_outcome`;
   `indeterminate` and `verify_rejected` units are listed with a cause and an
   owner (Kiln request or Slip package), at most 2 % of the target's units;
6. `wrong` 0, absolutely. In a target with tests, `wrong` also counts a test whose
   outcome differs while every unit linked into that binary was accepted by
   verify and the difference is not a declared name-derived string (§6 class T2).

A target is **met** when 1-6 hold on main, on two consecutive runs.

**The line** (one JSON line per run, per target; printed as one text line):
`target, commit, kiln_pin, units, verified / vbo / unchanged / indet /
verify_rejected / refused / frozen / broken, wrong, stop_reason, rounds, movers
round 1 -> final, moved %, pins, wraps, policy (entries asked / honoured),
witnesses (ok / failed), kept (held / via / held 0), tests (binaries, same /
differ / flaky), build (units without object), wall by phase, rss sum / max`.

New on the line: **`moved %`** = `movers_final / movers_round1` (a drop of over
10 points between two runs of a target is raised the same day); **witnesses**,
entities a target names that must end as movers or as stayers, the guard against
a vacuous pass (bound by the product through `slip units --name`, never by the
harness reading C++); **kept**, verify's proof that stayers stayed (§4.3).

## 3. Axis 1: more of LLVM, same migration (`llvm -> mason`, no policy)

Every target is the union of the link closures of its test binaries, read from
the CMake file API of the baseline configure (as WP-364 does). Owned:
`src/llvm`, `src/third-party/unittest`; rebuilt: `build`. Unit counts are
*measured*; times are *estimates* at `-j 8` for the migration (5-6 rounds, both
judges) plus two builds through the jobserver (10 tokens); the baseline build is
cached after the first run (§5.4).

| # | Target | Test binaries | Units (new vs earlier) | Est. run | Est. memory | New shapes |
|---|---|---|---|---|---|---|
| A0 | `support` | SupportTests | 297 | 35-45 min | plan 3 GB sum; build 6 GB | the bar (-128) |
| A1 | `adt` | ADTTests | 268 (+85 `unittests/ADT`) | 30-40 min | as A0 | template-dense tests of DenseMap, SmallVector, STLExtras, PointerUnion, ilist, typed tests; dependent names and ADL at instantiation; many anonymous-namespace helpers under `using namespace llvm;` |
| A3 | `ir-small` | AsmParserTests, SandboxIRTests, RemarksTests | 315 (+107: lib/IR 75, Remarks 11, Bitcode reader 5, AsmParser 3, SandboxIR 2, tests 11) | 45-60 min | plan 4 GB sum | **lib/IR**: X-macro `.def` lists (Instruction, Metadata, Value, Attributes), `CLASS##Info`, `DEFINE_TRANSPARENT_OPERAND_ACCESSORS`, generated `IntrinsicImpl.inc`/`Attributes.inc` (8638 `rebuilt` sites), `LLVM_INSTANTIATE_REGISTRY` (a macro that opens `namespace llvm`), friends at volume (867 PhysicalFriend seeds), the C API wrap/unwrap macros, `GraphTraits`/`DenseMapInfo`/`simplify_type` specialisations |
| A2 | `leaves` | Demangle, Bitstream, TargetParser, BinaryFormat, TextAPI, Option, TableGen, DebugInfoMSF, DebugInfoCodeView, FileCheck, TestingSupport, TestingADT, TestingAnnotation, CommandLineInit, LineEditor, DynamicLibrary (16) | 385 (+190: `utils/TableGen` 59, DebugInfo CodeView/MSF 44, TextAPI 15, BinaryFormat 14, tests 45) | 50-70 min | plan 4 GB sum | sixteen link units from one migration; nested namespaces `llvm::MachO`, `llvm::codeview`, `llvm::msf`, `llvm::opt`, `llvm::itanium_demangle` (opened by `DEMANGLE_NAMESPACE_BEGIN`); the full `llvm-tblgen`; a test that includes generated `Opts.inc`; a shared library loaded at run time (DynamicLibraryTests' PipSqueak) |
| A4 | `object` | ObjectTests, ObjectYAMLTests, ObjCopyTests, XRayTests, InterfaceStubTests, X86MCTests | 661 (+242: MC 91, Object 34, ObjectYAML 29, ObjCopy 22, Target/X86 MC 18, XRay 14) | 1.5-2 h | plan 6 GB sum; build 8 GB | YAML trait macros that open `namespace llvm { namespace yaml {` in a macro body (`LLVM_YAML_IS_*`), `llvm::object`, `llvm::ELF`, `llvm::COFF`, `llvm::objcopy::elf`; **first generated files that open `namespace llvm` themselves** (`X86GenInstrInfo.inc`), so S1g stayers at volume |
| A5 | `debuginfo` | DebugInfoGSYM, DebugInfoPDB, DebugInfoSymbolizer, Debuginfod, ProfileData, LLVMProfdata | 694 (+181: DebugInfo 140, ProfileData 18) | 1.5-2 h | as A4 | large class hierarchies with visitors (`CVSymbolVisitor`, `.def`-driven callbacks), `llvm::pdb`, `llvm::dwarf`, `llvm::gsym`, `llvm::symbolize` |
| A6 | `analysis` | BitcodeTests, LinkerTests, VectorizeTests, FuzzMutateTests, IPOTests | 1041 (+415: Transforms 269, Analysis 115) | 3-4 h | plan 8-10 GB sum at `-j 8`; run at `-j 6` if the pool is busy | pass classes and `PassInfoMixin`, `INITIALIZE_PASS*` and legacy pass registration, `STATISTIC`, `cl::opt` at volume, `PatternMatch` (ADL- and template-heavy), `llvm::PatternMatch`/`llvm::VPlanPatternMatch` nested views |
| A7 | `passes` | IRTests, AnalysisTests, ScalarTests, UtilsTests, CoroTests, InstrumentationTests, LLVMFrontendTests, PluginsTests | 1404 (+380: CodeGen 227, tests 121, Passes 7) | 4-6 h | plan 10-13 GB sum; `-j 6` | **the first tests of lib/IR itself**; `PassRegistry.def`; pass names derived from `__PRETTY_FUNCTION__` and `Name.consume_front("llvm::")` (`IR/PassManager.h:75`): the first expected *behaviour* difference (§6 class T2); loadable plugins |
| A8 | `codegen` | CodeGenTests, GlobalISelTests, MITests, MIRTests, X86Tests, AArch64Tests, MCTests, OrcJITTests, JITLinkTests, DebugInfoDWARFTests and 11 more | 1969 (+571: Target 144, ExecutionEngine 108, CodeGen 81) | 6-9 h | plan up to 13 GB sum; `-j 6` | target-generated code everywhere (`SDNode`, `MachineInstr`, `MCInst` named by `.inc` files): the pin cascade design 09 X6 predicts; JIT symbol lookup by mangled name |

Order of work: **A1 and A3 start together.** A1 costs machine time only and
should be near the bar. A3 is the maintainer's "lib/IR first": its floor is
measured and its cures are designed. A2 is breadth without depth: it runs
measure-only while A3 is in bring-up. A4 onward open one at a time, each only
when the one before is met or parked (§6.3).

**What A3 needs before its first build** (HANDOFF NEXT item 4;
`fable-macro-viability-2026-12-09.md` §1.3): the plan stops `pin_none` with
crossing 220 / macro_body 14 sites in 3 files, and 67 units are refused
`contested`. The designed cures are the macro second wave: M-3 carrier sites
(`CLASS##Info`, `DELEGATE(...)`, Kiln KM-4) and M-4 declarative landings
(`DEFINE_TRANSPARENT_OPERAND_ACCESSORS`, Kiln KM-3); both records are at the pin
once -134 lands. The slice's numbers overstate the closure's: in the slice
everything defined outside lib/IR stays (S2, 768 seeds), which puts users and
targets on different sides. So the first act on A3 is a plan-only run of the
closure at current main (about 45 min, no package); M-3/M-4 are sized on that.

**After a target is met** it joins the cumulative target `llvm-met` (the union of
every met target's binaries: one migration, all binaries built and run). The
nightly sweep runs `llvm-met` once (A0-A3: 679 units, not 1265 unit-runs).

## 4. Axis 2: other migration shapes on the same code

All shapes run on the SupportTests closure (297 units, 1350 tests) unless noted,
so every difference from A0 is the shape's.

| # | Target | Shape | Said how | Product change | New shapes |
|---|---|---|---|---|---|
| B1 | `support.dependents-stay` | **dependents keep the old root.** The library moves; `unittests/Support` and LLVM's gtest copy are not edited and keep writing `llvm::` | `--owned src/llvm --readonly src/llvm/unittests/Support --readonly src/third-party/unittest`, no policy | none | every entity a read-only unit names is pinned to stay (`not_owned` refusals, pin loop); read-only units reach movers *without naming them*: ADL, implicit conversions, instantiation of owned templates inside read-only code, owned macros expanded in read-only files, names found through the read-only file's `using namespace llvm;`. The test sources compile unmodified and all 1350 tests must match. The `gtest-all.cc` exclusion of WP-364 becomes this shape instead of a special case |
| B2 | `tp.dependency-stays` | **a dependency never migrates.** TargetParser and its tests move; ADT, Support, Demangle stay in `llvm` | `--owned` `lib/TargetParser`, `include/llvm/TargetParser`, `unittests/TargetParser`; `--readonly src/llvm`, `src/third-party`; tests TargetParserTests + SupportTests (201-unit and 297-unit closures, union about 305) | none | S1 at volume: every ADT/Support name used in moved code is written `llvm::X` per use (D8); specialisations of dependency templates for moved types (`DenseMapInfo<Triple>`-style) must stay in `llvm` and are wrapped; operators for `raw_ostream` found by ADL through a moved argument type; `mason` populated beside a fully live `llvm` |
| B3 | `support.stay-sys` | **a sub-namespace stays.** Everything moves except `llvm::sys` | policy `stay llvm::sys::*` | none (harness passes `--policy`) | the stayers' view of a nested namespace next to the movers' view (`llvm::sys` only, no `mason::sys`); 84 openings of `namespace sys`, mostly as `namespace llvm { namespace sys {`: wraps that close and reopen two levels; relative directives `using namespace sys;` (Program.cpp:18, Process.cpp:27, Chrono.cpp:16) inside moved code; `.inc` files included into the block (`Unix/*.inc`) |
| B4 | `support.stay-vocab` | **named entities stay.** About 12 vocabulary types stay (`StringRef`, `Twine`, `raw_ostream`, `ArrayRef`, `SmallVector`, `Error`, `Expected`, `DenseMap`, ...), the rest moves | policy, one `stay` per entity | none | the hardest partial shape: overload sets and operator sets split by side (`found_split`, operator split), S7 ties dragging specialisations, friends across the split, hidden friends, deduction guides. Pin cascades are expected; `moved %` and the witness list say whether anything is left |
| B5 | `support.only-sys` | **a nested namespace moves** (`llvm::sys` -> `mason::sys`); nothing else does | policy `only llvm::sys::*` | **new directive `only`** (§4.1) | the inverse proportion: most contexts stay and must name movers (`sys::path::append` inside `namespace llvm` becomes `mason::sys::...`); `mason` opened only for a nested namespace; directives and aliases to the moved namespace in 435 files of the tree, about 110 of them in the closure |
| B6 | `support.rename-sys` | **rename of a namespace that is not the root**: `--from llvm::sys --to llvm::msys` (clean name), then `--to llvm::os` (a name LLVM uses for locals) | the rule | none in the rule; **fixtures and an audit first** (§4.2) | the renamed component is not the first identifier of most names (`llvm::sys::fs` -> `llvm::msys::fs`) but is the first identifier of relative ones (`sys::fs::x` inside `llvm`); the nested opening form `namespace llvm::sys {` (rename the second component of one token run); capture of the new name by a local or member (`os`) |
| B7 | `object.rename-yaml` (after A4 is met) | non-root rename of a traits namespace: `llvm::yaml -> llvm::yml` on the `object` closure | the rule | none | specialisations written by users of the namespace all over the tree; openings made by macro bodies (`LLVM_YAML_IS_SEQUENCE_VECTOR`), which is tier-2 with many expansions |

Order: **B1, B3** (no product change; they start as soon as the harness can
express them), then **B2, B4**, then **B5** (needs `only`), then **B6**, B7 last.
This keeps the maintainer's order (partial, nested namespace, non-root rename).
B5's and B6's product packages are small and independent, so they are defined
early and are ready when their turn comes.

### 4.1 What the policy language is missing

Only one thing, for B5: **an allow-list**. `stay llvm::*` keeps everything,
nested namespaces included, and no directive takes a part back out; `moves` means
"override S2" and takes no wildcard.

Proposal: a fourth directive.

```
only <namespace>::*     # every entity under the prefix may move
only <entity>           # this entity may move (same target forms as `stay`)
```

- With at least one `only` entry, every owned unit under `--from` that no `only`
  entry binds is seeded into the stay set (rule S3, arm `outside_only`). S1-S8
  still apply to the bound units: an `only` unit can still end as a stayer, and
  the report says by which rule. `stay` wins over `only`.
- Resolution is §4.2's, unchanged; an entry that binds nothing is
  `PolicyNamesNothing`.
- Fold-only: map, reduce, apply and verify see a larger stay set and nothing
  else. Spec: `spec/migrate.md` §4.2, §4.3 (new arm), §7.
- Not proposed: a cross-parent rule (`--from llvm::sys --to mason::sys`). It needs
  a new block disposition (close the parent, open another); `only` reaches the
  same post-image through the proven root-rename-plus-wraps path.

Two things are missing *around* the language:

1. **The run does not say what became of each policy entry.** The summary has
   `bindings` (entry -> units), not how many of an entry's units ended on the
   side asked and which rule took the others (package R-1).
2. **A cross-parent or shorter `--to` is refused late and unnamed** (a string
   error from `plan_blocks` in the map). It should be an input error of the fold
   beside `to_tail`, named `to_parent`, before any map job runs (package N-1).

### 4.2 What the non-root rename needs before a corpus run

The rule shape is supported in the block planner and exercised only by guard
tests. Four places read `rule.from[0]`, which under a nested rule is the root,
not the renamed component: `relocate/survey_pp.rs:96` and `:519`,
`relocate/survey_names.rs:83`, `slip_reduce/src/survey.rs:1166`. Each is decided
by a fixture that fails on the wrong reading.

So B6 starts at rung 0: a fixture family `tests/transform/migrate/nested-*`
(about 20 hand-written cases, each judged by clang and `slip verify`) under
`--from outer::legacy --to outer::acme`: both opening forms (`namespace outer {
namespace legacy {` and `namespace outer::legacy {`), a relative first
identifier (`legacy::f()` inside `outer`), rooted and partly qualified names,
relative and qualified using-directives, an alias, a using-declaration, ADL
through a moved type, a policy stayer wrapped at two levels, a read-only user,
capture of the new name by a local, member or sibling namespace, a macro body
spelling the inner name, and a third level below it. A case that needs a record
Kiln does not give is a Kiln request with the case as its repro.

### 4.3 The verification story for partial moves

To show: (a) what was asked to stay is the same entity under the same name;
(b) every use, in moved code, staying code and unedited dependents, resolves to
the same entity as before; (c) what was asked to move did move, or the run says
why not.

- **(a) Stayers are proved, not assumed.** The declared container carries one
  namespace rule (`mason` is what `llvm` was) and a `kept` key per stayer or its
  cover. Verify classifies each kept key per observer: `held` (its own, unmapped
  key), `via` (a rule reached it: the edit moved a stayer; the observer is stale
  and rejected) or `unfit` (run not verified). Exists: `spec/verify.md` §9.2.
- **(b) Uses are compared by key in every observer whose inputs changed**,
  read-only main files included (`spec/harness.md` §6.6). The two views of a
  namespace merge under the rule and two entities never share a mapped key, so a
  call that switched from a staying overload to a moved one is a mismatch. Exists.
- **(c) Asked versus achieved is not verify's claim** (conformance, outside the
  trusted base) and is not printed today. R-1 prints it; the witness lists make
  it pass/fail per target.
- **Limit 1, `held 0`.** A kept key no folded observer holds rejects the run only
  when every observer of the plan is selected and folded; under `--only`, or
  with an unchanged or unverifiable observer, it is listed and changes no
  verdict. The harness selects by `--only` today. A target therefore runs on a
  **compilation database filtered to its closure** (the plan is the selection;
  this also retires WP-364's substring check), and the line prints `held 0`; a
  nonzero count is a triage item. No trusted-base change in this phase.
- **Limit 2.** Dependents in no compilation database are invisible; they are
  covered by what the user says (`stay`, or their database plus `--readonly`).
  B1 proves the second way.
- **The second witness is the build.** In B1 and B2 the unedited side is compiled
  from untouched sources against the edited headers and linked with the edited
  library: a wrong pin set is a compile error, a link error or a test difference.

Known output property, not a defect: a mixed block is always renamed and its
staying runs wrapped back (design 09 D5), whatever the proportion; B5's diff will
read `namespace mason { } namespace llvm { ... } namespace mason {`. "Wrap the
minority side" is new functionality for the after-breadth list.

## 5. Harness work

### 5.1 The target registry

A new tracked file `bench/targets.toml`, one table per target, read by
`xtask/src/corpus/targets.rs`. It replaces the constants in `support_tests.rs`
and the flag sets in `scripts/curve*.sh`.

```toml
[support]                         # A0
corpus = "llvm"
from = "llvm"
to = "mason"
tests = ["SupportTests"]          # selection = union of their link closures
owned = ["src/llvm", "src/third-party/unittest"]
readonly = []
rebuilt = ["build"]
tier = "landing"                  # landing | daily | nightly | weekly | manual
state = "met"                     # planned | bring-up | met | parked
max_rounds = 8
[[support.excluded]]              # a closure unit kept out of the migration
unit = "third-party/unittest/googletest/src/gtest-all.cc"
why = "Kiln records no ROUTES_COMPLETE for ... (probes/wp364-gtest-routes)"
until = "the Kiln record is at Slip's pin"

[support.stay-sys]                # B3
base = "support"                  # inherits every key of `support`
policy = "bench/policies/stay-sys.policy"
tier = "nightly"
state = "planned"
moved = ["llvm::StringRef", "llvm::raw_ostream"]             # witnesses
stayed = ["llvm::sys::path::append", "llvm::sys::fs::file_status"]
```

Further keys: `only` (substring selection, for the diagnostic `lib-ir-slice`
line, no tests), `[[<t>.expected_diff]]` (test id, why, until: §6 class T2),
`[[<t>.patch]]` (a companion patch applied after `final.patch`),
`[[<t>.frozen]]`, `budget_minutes`, `budget_rss_gb` (1.2 times the first measured
run), `jobs`. Every `why` names a Kiln request or a Slip package; every `until`
is a condition somebody can check. A lint (existing lint step, no build) refuses
an unknown key, a policy file `Policy::parse` rejects, an entry without `until`,
and `state = "met"` with an unowned `expected_diff`.

### 5.2 Commands

```
cargo xtask corpus target list
cargo xtask corpus target run <target> [--plan-only] [--no-tests] [--keep]
        [-j <n>] [--slip <path>] [--history-dir <dir>]
cargo xtask corpus target sweep --tier <tier> [--history-dir <dir>]
cargo xtask corpus target plot [--history-dir <dir>]
```

- `run` is today's `migrate::run_recorded` plus today's `support_tests` build,
  run and compare, driven by the registry row. A target without `tests` is the
  curve (plan, overlay, both judges). `--plan-only` stops after the pin loop.
- Selection is a **filtered compilation database** in the work directory (the
  closure's entries of the corpus database, byte for byte) passed as `--db`.
  `--policy` goes through to `slip migrate run`.
- Results: `bench/results/targets/<target>.json` (untracked). History:
  `<history-dir>/<target>.jsonl`, one line per run (§2). The default is
  `bench/history/targets/`; **the coordinator's scripts pass a directory of the
  workspace repository (`curves/`)**, so lines are committed and pushed without
  a Slip pull request and are no longer restored away. `scripts/curve.sh` becomes
  `target run support --no-tests --history-dir ...`.
- `plot`: one series per target (verified + vbo %, moved %, wrong), and the
  table of the daily report.
- `corpus migrate` and `corpus support-tests` stay as aliases until the registry
  rows reproduce their numbers exactly (H-1's and H-2's acceptance).

### 5.3 Tests before and after, for N binaries

Generalising WP-364: one baseline copy and build, one migrated copy and build,
each building the target's binaries **one after another** (`make -k T1`, then
`T2`, ...) so links never overlap; each binary run with `--gtest_output=json`
(baseline twice for flakes) and compared per test id. One file-API query gives
the closure of all binaries. A binary whose build fails is `build_failed` with
all its tests as differences; the others still run.

### 5.4 Cost, and nothing of it in CI

- **Hosted CI builds no LLVM and runs no target.** CI gains the registry lint,
  unit tests of `targets.rs` on the existing `tiny` fixture corpus, and the
  fixture families of N-1 and O-1: under 60 CPU-seconds in all, stated head vs
  main per step in each review.
- **Baseline cache.** The baseline tree, build and two test reports depend on the
  corpus pin, the configure stamp and the test list, not on Slip. Kept read-only
  in `$SLIP_BUILD_ROOT/baseline/<corpus>/<stamp>-<tests digest>/` and reused: one
  build instead of two on every later run. The reaper keeps registry targets'
  caches only.
- **Tiers on this host** (10 jobserver tokens, corpus `-j 8`, one target run at a
  time, never beside a full local gate): `landing` = the lib/Support line after
  every migration-path landing (7.5 min, unchanged); `daily` = the targets in
  bring-up, one per axis; `nightly` = `llvm-met` and every met axis-2 target in
  sequence, budget 3 h (past it, the largest moves to `weekly`); `weekly` /
  `manual` = A6 and larger, and the diagnostic slices.
- Every run records wall and RSS per phase and per build; a run over 1.5 times
  its registry budget is raised the same day; the first OOM kill steps `-j` down
  and is told to the maintainer.
- Draft only (H-4): share the round-0 parse between the migration and the verify
  store and between targets of one Slip digest. Only if nightly overruns twice.

## 6. The failure triage loop

### 6.1 Classes

A target's first run is read in this order; each bucket gets exactly one class.

| Class | Seen as | Owner | Action |
|---|---|---|---|
| **W** wrong | `wrong` > 0; or T1 below | Slip trusted base or Kiln fail-open | stop the target (§6.3 rule 1); reduce to a case under 30 lines with a clang proof; fix before anything else on that target |
| **P** plan gap | `refused`, `pin_none` floor, `stop_reason` other than `refusal_free`; read from `pins-explain.<round>` by reason and macro | Slip planner | bucket by (reason, macro or entity family); known designed class -> its package; new class -> one probe, then a package or a Fable revisit |
| **F** frozen | map failed, `h_violation`, fold error | Slip (fold, requalify) | repro; a package per cause |
| **C** caught | `clang_rejected` or `broken` with verify not accepting | Slip planner (verify did its job; not wrong) | repro becomes a fixture; package |
| **V** verify cannot map | `verify_rejected` with clang accepting; bucketed by finding kind and entity family, as -135 did (L, D, N, S) | first suspect Slip verify reading an existing record; then Kiln record missing; last a real change (then it is class C) | per bucket: does Kiln's dump of the repro hold the record? yes -> Slip package; no -> Kiln request |
| **K** Kiln record missing or fail-closed | `indeterminate` by cause; observer errors (`lookup_unknown`, no `ROUTES_COMPLETE`); survey failures | Kiln | minimal repro on a `probes/*` branch + the record wanted, sent in the hourly batch; the unit goes into the registry as `frozen`/`excluded` with `until`; **no Slip workaround** |
| **H** harness | build fails although clang accepted every unit; a unit without an object; closure or selection wrong; patch does not apply | harness | fix in `xtask`; never a product change |
| **T1** test differs, unexplained | a test's outcome differs and every unit of its binary is verify-accepted | treated as **W** | as W |
| **T2** test differs, name-derived | the difference is a string derived from a name (`__PRETTY_FUNCTION__`, `typeid().name()`, a stringised name) that verify lists in its notes (`spec/verify.md` §4.4) | the migration's user (a companion patch), not Slip | registry `patch` or `expected_diff` with the note cited; counted on the line as `declared`, never as same |
| **T3** test differs, unverified unit | the binary links a unit verify did not accept | follows that unit's class | no separate package |
| **G** generated-code ceiling | `rebuilt` sites and S1g seeds dominate the stay set; `moved %` collapses | design decision (derived edits, design 09 §10) | report with numbers; no package in this phase |
| **X** cost | over budget, OOM, `max_rounds` reached | Slip or harness | same-day note; package if it blocks a tier |

The Slip-or-Kiln test for every P, V and K bucket, before a package is written:
reduce to a small case and read Kiln's record of it. Record absent or wrong ->
Kiln request. Record present and Slip misreads it -> Slip package. Slip computes
the answer itself (lookup, token boundaries, a macro's shape) -> fix-up
infrastructure: a finding against Slip *and* a Kiln request for the record.

### 6.2 What is written down

One short file per target in the workspace, `research/breadth/<target>.md`: the
last line and the bucket table (class, units and sites, repro branch, owner,
package or Kiln id, or "not packaged: <why>"). Rewritten at each triage, not
appended; the board holds the packages.

### 6.3 Stop rules (landings come first)

1. **`wrong` > 0 on any target**: no target opens and that target's other buckets
   wait until the fix lands and every met target has re-run clean.
2. **Landing first.** While a verdict is undecided, an approved PR is unlanded or
   a block names landed work, no target run starts and no bucket is packaged.
3. **One target in bring-up per axis.** A measure-only run of the next target (at
   most one a day) produces a triage file, not packages (W excepted).
4. **A bucket becomes a package only if** it blocks the bar and is among the
   three largest by units, or it is W, F or C. The rest is listed.
5. **At most 6 open breadth fix packages** (4 streams + 2 queued).
6. **Park, don't wait.** A target whose remaining blockers are all Kiln-owned is
   `parked` with the request ids and the next of its axis opens. More than 3
   parked on Kiln: stop opening targets; take the list to the maintainer.
7. **Time box.** A target 3 days in bring-up, or a bucket through 3 fix rounds,
   goes to the PLAYBOOK revisit trigger (Fable) or is parked with the reason.
8. **Met with exclusions** up to 2 % of units, each with `until`; above, not met.
9. **A met target that regresses** (nightly) outranks every bring-up package.
10. **`moved %` under 20 %** on an axis-1 target, or a failed witness on axis 2,
    is reported as "verified but nearly vacuous" and does not count as met; no
    package follows unless a Slip defect is behind it (class G is not one).

## 7. Package drafts

One implementer, about 4 streams: **H** harness (`xtask` only), **I** lib/IR
floor (macro code), **S** shapes (fold, relocate fixtures), **T** triage fixes as
they appear. Goals to define first (`work_update goals`): `breadth-harness`,
`breadth-llvm` (axis 1), `breadth-shapes` (axis 2).

Every brief carries this block verbatim (RULES below):

> RULES. (1) No second reader: nothing in Slip decides lexing or C++ semantics
> that Kiln owns; a missing or wrong Kiln record is a Kiln request with a minimal
> repro, never Slip fix-up infrastructure; say so in the handback if you met one.
> (2) Every review finding's repro lands as a permanent non-`zz` test in its fix
> round. (3) `wrong` 0 is absolute: a change that can make verify accept more
> names its trusted-base argument. (4) CI cost: state head vs main per step and
> per test binary (CPU, not only wall). Name the curve number or target the
> package moves.

| Ref | Title | Stream | depends_on | Goal |
|---|---|---|---|---|
| H-1 | Target registry and `corpus target run` for curve-only targets | H | none | breadth-harness |
| H-2 | Tests before and after for any registry target | H | H-1 | breadth-harness |
| R-1 | Run summary: policy asked vs achieved, witnesses, kept counts | S | H-1 | breadth-shapes |
| I-1 | Macro carrier sites (M-3) | I | -134 | breadth-llvm |
| I-2 | Macro declarative landings (M-4) | I | -134 | breadth-llvm |
| N-1 | Nested rule: fixtures, `from[0]` audit, `to_parent` refusal | S | none | breadth-shapes |
| O-1 | Policy directive `only` | S | none | breadth-shapes |
| H-4 | (draft, unassigned) share round-0 parses across judge and targets | H | H-2 | breadth-harness |

**H-1. Target registry and `corpus target run` for curve-only targets.**
Do: `bench/targets.toml` and `xtask/src/corpus/targets.rs` as design §5.1-§5.2:
parsing with `base` inheritance, the lint, `target list`, `target run` for
targets without tests and `--plan-only`, `--policy` pass-through, the filtered
compilation database for closure targets (closure code moves out of
`support_tests.rs` unchanged), per-target result and history files,
`--history-dir`, `target plot` with one series per target, `moved %` on the
line. Declare every target of §3 and §4 as `planned`. `spec/harness.md` §6.6
gets a registry subsection.
Done: `target run support --no-tests` and `target run lib-ir-slice --plan-only`
reproduce `corpus migrate` unit for unit at one commit (handback shows both
result files' totals and an empty per-unit diff); unit tests on the `tiny`
corpus cover inheritance, lint refusals, history append and the filtered
database; no hosted job builds LLVM. RULES.
Review notes: the filtered database (same observers, ids and plan as `--only`?);
a target silently inheriting a policy; history lines of two targets mixing; lint
holes; CI seconds added.

**H-2. Tests before and after for any registry target.**
Do: generalise `corpus support-tests` into `target run` for targets with `tests`
(§5.3): N binaries from one closure union, sequential builds, per-test
comparison per binary, the baseline cache (§5.4), registry-driven
`owned`/`readonly`/`excluded`/`frozen`/`patch`/`expected_diff`, T2 entries
counted as `declared`, `target sweep`. `support-tests` becomes an alias.
Done: `target run support` reproduces checkpoint -128's result (closure,
per-test comparison, status); `target run adt` and `target run
support.dependents-stay` run end to end and their first lines are in the
handback whatever they say (failures are results, not fixed here); a second run
reuses the baseline and says so; WP-364's tests pass or are ported. RULES.
Review notes: the cache key (stale baseline after a corpus or toolchain
change); a failed build reported as `same`; a test on one side only; read-only
sources byte-identical in the migrated tree; no `-j` of its own; reaping on
every exit path.

**R-1. Run summary: policy asked vs achieved, witnesses, kept counts.**
Do: `slip migrate run`'s summary gains, per policy entry, the units bound, how
many ended on the side asked, and the rule and arm that held each of the others
(the fold already has `bindings` and the stay explanation). The harness
resolves the registry's `moved`/`stayed` witnesses through `slip units --name`
(the product's binding; `xtask` parses no C++), copies verify's `held` / `via` /
`held 0` counts from the report, and prints all three. A failed witness fails
`target run` with status `vacuous`, never `wrong`.
Done: fixtures for an entry honoured, overridden by S7, and overridden by a pin;
a witness that binds nothing is an error naming it; the lib/Support line changes
only by the new fields. RULES.
Review notes: a witness bound by display text instead of the designator index;
counts that disagree with `stay-explain`; any new string handling of C++ names.

**I-1. Macro carrier sites (M-3)** and **I-2. Declarative landings (M-4).**
Do: as designed in `fable-macro-viability-2026-12-09.md` §3.3 and the 12-08
placement-certificate design, on Kiln KM-4 and KM-3 at the pin -134 brings.
Size against the plan-only run of the `ir-small` closure (its `pins-explain`
arrives on a `probes/*` branch), not against the lib/IR slice.
Done (I-1): the `pasted` and `crossing` carrier sites (`CLASS##Info`,
`DELEGATE(...)`, `DEFINE_GETIMPL_LOOKUP`) are written, or refused with a named
cause and a pin. (I-2): `DEFINE_/DECLARE_TRANSPARENT_OPERAND_ACCESSORS` sites
written or kept. Both: `ir-small` floor sites fall to the figure the handback
predicts; lib/Support line unchanged; wrong 0. RULES.
Review notes: any place that decides a token boundary, a paste result or an
argument's extent without a Kiln record; unanimity across expansions; the verify
obligation for each new edit kind.

**N-1. Nested rule: fixtures, `from[0]` audit, `to_parent` refusal.**
Do: §4.2. The `nested-*` fixture family (about 20 cases, clang and `slip verify`
as oracles) under `--from outer::legacy --to outer::acme`; decide each of the
four `rule.from[0]` readers with a fixture that fails on the wrong reading; make
a `--to` with another parent, or shorter than `--from`, an input error of the
fold (`to_parent`) beside `to_tail`. A case that needs new C++ knowledge stays a
named refusal and is reported with the Kiln record it would need.
Done: every case passes or refuses by name, none `xfail`; root-rule fixtures and
the lib/Support line unchanged. RULES.
Review notes: write three more nested cases (capture of the new name, alias
chains, a macro spelling the inner name); any reader still taking `from[0]`.

**O-1. Policy directive `only`.**
Do: §4.1: parse, validate and canonical order in `slip_model::migrate::Policy`;
resolution and the `outside_only` seed in the fold; `stay` wins; bindings,
notes, survey report; `spec/migrate.md` §4.2, §4.3, §7 and design 09 §3.1.
Fixtures: only a nested namespace moves; only one entity moves; `only` and
`stay` on one unit; an `only` unit kept by S7 (reported); `only` naming nothing.
Done: fixtures pass with clang and verify; a policy without `only` gives a
byte-identical basis; `target run support.only-sys --plan-only` runs (its result
is a measurement). RULES.
Review notes: basis digests changing for policies without `only`; wildcard reach
(unnamed and inline namespaces, TU-local units); an `only` unit staying with no
line in the report.

**Checkpoints** (`checkpoint: true`; the coordinator closes one when its target
is met as §2 defines):

| Ref | Target | depends_on |
|---|---|---|
| C-A1 | `adt` | -128, H-2 |
| C-A3p | `ir-small` plan refusal-free | H-1, I-1, I-2 |
| C-A3 | `ir-small` met | C-A3p, H-2 |
| C-A2 | `leaves` | H-2 |
| C-A4 ... C-A8 | `object`, `debuginfo`, `analysis`, `passes`, `codegen` | each on the one before, C-A4 on C-A3 |
| C-B1 | `support.dependents-stay` | -128, H-2, R-1 |
| C-B3 | `support.stay-sys` | -128, H-2, R-1 |
| C-B2 | `tp.dependency-stays` | C-B1 |
| C-B4 | `support.stay-vocab` | C-B3 |
| C-B5 | `support.only-sys` | C-B3, O-1 |
| C-B6 | `support.rename-sys` | N-1, H-2 |

A fix package found by triage is defined when it appears, with its real
predecessors in `depends_on`, and its target's checkpoint gets it added to
`depends_on` in the same call.

**Order to define in:**

1. Goals. Then one `work_define` batch: H-1 (ranked just under the open
   SupportTests packages), N-1 and O-1 ready; H-2 and R-1 on H-1; I-1 and I-2 on
   -134; every checkpoint. The four streams are then H-1, N-1, O-1 and what is
   left of -134/-136; I-1/I-2 take the stream -134 frees, H-2 takes H-1's.
2. When -128 closes, the coordinator measures with today's commands (`corpus
   migrate`, one `--only` per closure path, `--keep`): the `ir-small` plan, whose
   numbers go to I-1/I-2, and the `adt` curve without tests.
3. When H-2 lands: first runs of `adt`, `support.dependents-stay`,
   `support.stay-sys`; triage; define the top buckets.
4. `leaves` measure-only; later targets one at a time under §6.3.

## 8. Risks: the shapes expected to break, and why

Axis 1:

1. **Generated code (class G).** `IntrinsicImpl.inc`, `Attributes.inc`, then every
   `*Gen*.inc` of the targets. Never edited; what they name is pinned, what they
   declare stays (S1g). From A4 they dominate the stay set; at A8 the migration
   is correct, verified and nearly empty. The cure is functionality.
2. **Strings made from names (class T2).** `PassInfoMixin::name()` strips
   `"llvm::"` from `__PRETTY_FUNCTION__`; pipelines print and parse those names.
   IRTests and AnalysisTests (A7) will differ: the first companion patch.
3. **Macros that open the namespace**: `LLVM_INSTANTIATE_REGISTRY`
   (Registry.h:138), `LLVM_YAML_IS_*` (YAMLTraits.h:2059-2136),
   `DEMANGLE_NAMESPACE_BEGIN`. One body, many expansions: tier 2 needs all of
   them to agree. Draft -110 covers part.
4. **The second macro wave** on lib/IR: designed, unbuilt, sized on a slice.
5. **Friends at volume** (867 PhysicalFriend seeds on the slice): each ties two
   units to one side; refusals where a friend names a macro-made class.
6. **Template-dense tests (A1)**: more Kiln fail-closed keys, so more
   `verified_by_outcome` and `indeterminate`; dependent ADL at instantiation is
   refused and pinned today, so ADT headers lose movers.
7. **Text no observer parsed**: `assert`/`LLVM_DEBUG` arguments in a Release
   build, `Windows/*.inc`. Not edited, not verified, not caught by tests built in
   the same configuration (M-5 is outside this phase; `dropped_runs` stays on
   every line).
8. **Scale.** Every pin round maps every unit again: 1404 units at 6 rounds is
   hours; fold and reduce memory above 1000 units is unmeasured.
9. **Build-system edges**: binaries needing a loadable module or helper built
   outside the link closure (DynamicLibraryTests, PluginsTests); tests reading
   source-tree inputs by path.
10. **Kiln fail-open fixes in flight** (WP-5068 and others) move units from
    `verified_by_outcome` to `indeterminate` on every target at a pin move.

Axis 2:

11. **Overload and operator sets split by side** (B4 most, then B1). An
    unqualified call whose candidates come from both namespaces cannot be written
    to find the same set; it is refused and pins the set to one side. Expect long
    pin cascades; witnesses tell a thin result from a vacuous one.
12. **Read-only code that reaches a mover without naming it** (B1): ADL through an
    argument type, an implicit conversion, an owned template instantiated in the
    read-only unit, an owned macro expanded there, a name found through that
    file's own `using namespace llvm;`. Each needs Kiln's record of a lookup at a
    place Slip may not edit; gaps are class K. A miss verify also missed would be
    `wrong`; the unmodified build is the second net.
13. **Specialisations of a staying template for a moving type** (B2, B4):
    `DenseMapInfo`, `format_provider`, `yaml::MappingTraits`, `simplify_type`:
    wraps in headers, at two levels, sometimes inside a macro.
14. **Relative names and directives** (B3, B5, B6): `using namespace sys;` and
    `sys::fs::x` inside `namespace llvm`.
15. **Wraps in awkward places**: a staying run cut by `#if` or `#include`, blocks
    opened by a macro, `.inc` files included inside the block. Each is a designed
    refusal that pins the block; a partial move can degrade to "nothing moved".
16. **The nested rule** (B6): readers of `from[0]`; capture of the new name (`os`
    is a common local); platform files never parsed keep the old name.
17. **Tier-2 macro bodies in partial moves**: one `#define` expanded on both sides
    needs one spelling right for both; otherwise its entities are pinned.

## 9. What axes 1 and 2 must leave ready for axis 3 (other codebases)

- The registry keys nothing to LLVM: corpus, tests, ownership, policy and
  exclusions are data; closures come from the CMake file API. The one
  LLVM-shaped part is the gtest JSON report: the comparison takes a report
  reader per target kind so CTest or another runner can be added.
- Every exclusion and expected difference has an owner and a removal condition,
  so a new codebase starts with an empty list.
- The triage classes and bucket file are codebase-neutral; B1/B2 (ownership-
  driven) are how a codebase with third-party dependencies will first be run.

## 10. Decisions for the maintainer (defaults taken above)

1. **Closures, not directories**, are the targets; "lib/IR first" is the
   `ir-small` closure, the 75-unit slice stays a diagnostic line. Default: yes.
2. **A test difference from a name-derived string that verify lists** is
   `declared` (a companion-patch entry with a reason), not `wrong`; any other
   difference on verified code is `wrong`. Default: yes.
3. **`only` is the one policy-language addition of this phase.** Default: yes.
4. **`moved %` is reported, not gated** (lib/Support today: 912 of 1664, 55 %);
   reducing the loss belongs to the functionality phase. Default: yes.
5. **Curve history is committed in the workspace repository** (`curves/`), not in
   Slip's. Default: yes.
