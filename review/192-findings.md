# WP-192 review findings (head `35bdeea58`, origin `wp/192-merge175`)

Independent review (Opus). Worktree `slip/.worktrees/review-192`. The probes
are committed there as `9e51a5e8d` (`crates/slip_refactor/tests/zz_192_probes.rs`,
not pushed). **Every build was a debug build.** Logs are in
`/Volumes/AgentWork/slip-helper/.build/review-192/`: `p1.log` and `p2.log`
(probes), `corpus*.log`, `q7/`, `mut/`, `mut.out`.

## Verdict: FIX ROUND

1. **Five facts misstate the TU** in ways a later fold will trust (S4 in
   M4-R2, U1/U3 in M4-R4): WA1 to WA5.
2. **Two of the WP's six mutations are not really killed.**
   - M4 survives outright: the pass counter is a literal (MF2).
   - M5 is killed only by fixtures, not by the test the landed brief names (MF3).
3. **All six of my own row-level mutants survive every non-`zz` test** (MF3).
4. **Rung 1 could not produce a report on any `lib/Support` TU**, because of
   two failures in WP-175 code (C1, C2). This CLI is the first thing to
   reach that code end to end.

Rawness (Q1) holds. Q7's regressions are all green.

## Wrong answers

### WA1 (kind 17 `adl_uses`): an operator use's associated set is taken from the callee's parameter types, not the operands

**Bug class.** The associated set of an operator expression is computed from
the selected function's declared parameter types:
- `survey_adl.rs:244-316` `record_operator_use`;
- memoised by callee in `op_assoc_cache`; the comment at 181-183 says this
  was done for speed.

09 §3.3's adl-uses row says "for an operator expression, Slip's computed
set". R6b says "the full associated set from the canonical operand types".
The two differ whenever an operand reaches the parameter through a
derived-to-base or a converting conversion.

**Minimal TU** (`zz_192_op_derived_operand`, `p2.log`):
```cpp
namespace other { struct Base {}; }
namespace legacy {
  struct D : other::Base {};
  bool operator==(const other::Base&, const other::Base&) { return true; }
}
int use() { legacy::D d1, d2; return d1 == d2; }
```
- **Written:** `legacy::operator== how=Adl ents=[Base] nss=[other]`.
- **Should be:** `ents=[D, Base] nss=[legacy, other]`.
- **Second case,** same class (`zz_192_adl`): `other::OD : legacy::OB` with
  `a == b` writes `ents=[OB] nss=[legacy]` and misses `OD` and `other`.
- **Effect.** With `D` staying, S4 (b) must hold the operator, because
  `legacy` is the namespace of an associated entity. The written set holds
  nothing under the rule root, so the operator moves and the use loses it
  (`operator_split`).
- **Fix.**
  - Per operator row, take the operand types of its expression:
    `slip_kiln::written::operator_exprs`, or `associated_set_of_types`
    over the operands' canonical types.
  - Memoise by the tuple of operand types.
  - Only operator rows whose callee or set touches `from` need the walk.
  - A K6 `Unknown` entry makes the row `assoc_unknown`.

### WA2 (kind 21 `directives`): a directive inside `extern "C"`/`extern "C++"`/`export` is recorded as block scope

**Bug class.** `classify_directive_scope` (`survey_directives.rs:473-505`)
treats every context that is not the TU or a namespace as a block. Linkage
specifications and export blocks are transparent.

**Minimal TU** (`zz_192_directives`, `p1.log`, `a.cpp`):
```cpp
namespace legacy { namespace in { int a(); int b(); } }
namespace acme { int a(); int z(); }
extern "C" { using namespace legacy::in; }
int after() { return b() + acme::z(); }
```
- **Written:** `off=32 pos=3 scope=Block { end_unit_pos: 3 }`. That is an
  empty reach.
- **Should be:** `scope=Namespace([])`: global scope, reaching the rest of
  the TU.
- **Effect.** U1 decides pairing or retargeting from the tokens in the
  directive's reach. With an empty reach it misses captures after the block:
  - A later `a()` that finds `legacy::in::a` today becomes ambiguous with
    `acme::a` once the directive is paired.
  - Any header that wraps `using namespace` in `extern "C++" {}` is hit
    the same way.
- **Fix.** Walk the context through `LinkageSpec`/`Export` to the enclosing
  namespace. 175's `unit_holding` already does this (`keyless.rs:136`).

### WA3 (kinds 21, 24): keyless units reached through a directive or alias are dropped silently (175 review's WL1)

**Bug class.** `reached_by_udir`, `reached_by_alias` and the `ns_members`
behind `before_sample` keep only units with a key. `unit_key` gives
`None`/`Err` for a keyless unit and the row is skipped
(`survey_directives.rs:94-113`, 170-206). The entry then claims to reach
exactly those keys.

**Minimal TU** (`zz_192_aliases_keyless`, `p1.log`):
```cpp
// x.h
namespace legacy { namespace in { template<class T> requires([]{return true;}()) int rf(T){return 3;} } }
// p.h
namespace legacy { namespace in { struct P { int v = 1; }; int f(); int g(); } }
// c.cpp
namespace GL = legacy::in;
int gcaller() { return GL::rf(0); }  int gother() { return GL::P{}.v; }
// d.cpp
using namespace legacy::in;
int c2() { return rf(0) + P{}.v; }
```
- **Written:**
  - alias `GL reached=[P]`;
  - the d.cpp directive `reached=[P] before=[g, f, P]`.
- **Should be:** the keyless `rf` is listed, or flagged.
- **Effect.** 175 refuses keyless units, so `rf` effectively stays. U3/U1
  see only `P`, so they can re-point `GL` or retarget the directive to
  `acme::in` while `rf` stays. Then `GL::rf(0)` and `rf(0)` break.
- **Must-fix: add these fields.**
  - `AliasEntry.reached_unkeyed: bool`.
  - `DirectiveEntry.reached_unkeyed: bool` and `DirectiveEntry.before_unkeyed: bool`.
  - Set them when a reached or earlier member has no unit key
    (`Holder::Text`/`Outside` included).
  - The fold reads a set flag as "reaches a stayer".

### WA4 (kind 24 `aliases`): an alias's reach misses alias-of-alias and directives written through the alias

**Bug class.** An alias is credited only when it is itself a qualifier entry
(`survey_directives.rs:100-116`).

**Same TU** as WA3 (`c.cpp`):
```cpp
namespace GL2 = GL;  int via2() { return GL2::f(); }
namespace uns { using namespace GL; int viaudir() { return g(); } }
```
- **Written:**
  - `GL reached=[P]`;
  - `GL2 reached=[f]`;
  - the `uns` directive `reached=[g]` (this row is right).
- **Should be:** `GL reached=[P, f, g]` (plus WA3's flag for `rf`).
- **Effect.** `f` and `g` are declared-only, so they are S2 stayers. U3
  sees nothing staying through `GL` and re-points it to `acme::in`. Then
  `GL2::f()` and `g()` name entities that do not exist.
- **Fix.**
  - Credit every alias on the `resolve_alias` chain of a qualifier alias.
  - Credit a directive's reached keys to the alias chain that the
    directive's nominated name is written through.
  - 175's `alias_ties` (`keyless.rs:452`) has the same gap. Tell 175's owner.

### WA5 (kind 25 `uncovered`): an argument dropped by a nested macro is not reported

**Bug class.** An argument counts as unsubstituted only when the directly
invoked macro does not use that parameter
(`survey_pp.rs:350-385`, `param_uses(exp.def, p).is_empty()`). A parameter
forwarded to an inner macro that drops it is never parsed and is not
reported.

This is LLVM's shape under `NDEBUG`:
`LLVM_DEBUG(X)` → `DEBUG_WITH_TYPE(DEBUG_TYPE, X)` → `do { } while (false)`.

**Minimal TU** (`zz_192_uncovered_nested`, `p1.log`):
```cpp
namespace legacy { int dbgs(); }
#define DEBUG_WITH_TYPE(TYPE, X) do { } while (false)
#define LLVM_DEBUG(X) DEBUG_WITH_TYPE("t", X)
#define RO_ASSERT(X) ((void)0)
void f1() { LLVM_DEBUG(legacy::dbgs()); }
void f2() { RO_ASSERT(legacy::dbgs()); }
```
- **Written:** one range, `[146,160) UnsubstitutedArg toks=[dbgs, legacy]`
  (only `f2`).
- **Should be:** two ranges; `f1`'s argument is missing.
- **Effect.** `f1`'s argument is never edited or reported, and a
  non-`NDEBUG` build of the post-image fails. Every `LLVM_DEBUG` in LLVM
  is this shape.
- **Fix.** Decide per argument range: it is uncovered iff no token of the
  final expansion stream has an `Arg` origin inside it, followed
  transitively through nested expansions (pp origins File/Arg/Body/Made).

## Must-fix (besides the WAs)

### MF1 (kind 16 `signatures`): a template's signature merges its instantiations, and a dependent parameter type is written as unknown

`collect_signatures` (`survey_adl.rs:44-130`) skips only `Pattern` decls, so
implicit instantiations are merged into the template's key. From
`zz_192_adl`:

| Template | Written |
|---|---|
| `template<class T> bool operator<(const T&, const T&)` | `unk=true ents=[G]` |
| `thook(W<T>)` | `ents=[W, O] nss=[legacy, other]` |
| `targhook(T)` | `ents=[H, S]` |

What 09 S4 says:
- (a) is "the A that ADL associates with its parameter types";
- `template <class T> int hook(const T &)` "has an empty signature set".

So the row depends on which instantiations exist, and S4 (a) can hold an
operator template that no ADL use needs. Calling the set unknown is also
wrong: unknown is only for the closed list U1–U7.

**Fix.**
- Skip implicitly instantiated Function decls.
- Dependent types contribute nothing.
- Set `unknown` only for U1–U7.

### MF2: `m4.s0.directive_table_passes` is a literal

`build_directive_table_one_pass` has `let passes: u64 = 1`
(`survey_directives.rs:316`). Neither the counter nor
`survey_directive_table_one_pass` and the fixture
`survey-directive-table-one-pass` can fail. The WP's mutation 4 (a rebuild
per directive) **survives** every test.

**Fix.** Count the builder's own invocations, summed per unit.

### MF3: the survey's per-row content is mostly unasserted

- `raw_fact_invariance_all_13_survey_kinds` extracts identical inputs twice.
  The policy only enters at the fold, so it cannot fail on a map-side
  filter. The WP's mutation 5 (root entities filtered by "defined here", the
  map's proxy for S2) passes it and is killed only by the fixtures
  `survey-declared-never-defined` and `survey-estimate`.
- My six row-level mutants all **survive** every non-`zz` test (Q6):
  - O1: read-only refs from per-specialisation rows;
  - O2: directive `reached`;
  - O3: alias `reached`;
  - O4: unsubstituted-arg ranges;
  - O5: shadow scope kind;
  - O6: operator `assoc_unknown`.

**Fix.**
- Add row-level expectations per kind: a fixture or `relocate_survey`
  asserting decoded rows, as in the shapes of `zz_192_probes`.
- Include each WA's TU as a regression.
- Correct the landed brief's killer for mutation 5.

## Should-fix

- **SF1 (kind 19):** every namespace-scope variable definition writes
  `is_defined=false`. Examples: `int x;`, `inline auto lam = …;`,
  `inline V vv{1};`. `is_decl_defined` (`survey_names.rs:675`) uses
  `ast.definition`, which covers functions and classes only. Today only
  classes are read, so the report is unaffected, but the fact is false.
- **SF2 (Q5, kinds 17 and 19 vs 175 FR12):** a lambda's closure type is
  written as its own unit.
  - Written: ADL `hook2(legacy::lam)` gives `ents=[c8071b91]` (the closure
    type), and root `operator()` has `unit=c8071b91`.
  - Should be: 175's `unit_holding` (`keyless.rs:125-146`) makes `lam`
    (`1ee259ca`) the holder.
  - Fix: route the survey's `unit_key` calls through `unit_holding`, and
    flag `Text`/`Outside` as WA3 does.
- **SF3 (kind 25):** the spec says the fact is "Emitted for **every** owned
  file read … even with an empty `ranges` list" (`spec/migrate.md:687`).
  The writer emits only for non-empty ranges or read-only-only entry
  (`survey_pp.rs:450-455`). The report compensates with census counts
  (`survey.rs:909-912`), and I found no disagreement, but spec and code
  differ. Emit the empty fact, or specify and test the compensation.
- **SF4 (report §11):** the text omits the `m4.s0.*` totals, which §8.2
  lists and JSON has. JSON omits `s4_list`/`s5_list`, which text prints as
  pending. So text and JSON do not carry the same content.
- **SF5 (report §5):** the macro "vote" is inferred from
  (referent moves, context moves, qualified), not from reduce's unanimity
  (09 §9.2). It can say agree or diverge falsely. Label it estimated, or
  drop it.

## Notes

- **N1:** a header blob with a directive row carries `unit_pos`, so it is
  one blob per TU position. It is raw; it only costs dedup.
- **N2:** no directive table is written when no destination-closure
  identifier occurs (`survey_directives.rs:318-325`). The spec should say
  U1 reads "no table" as "no capture".
- **N3:** `before_sample` excludes nested namespaces of the nominated
  namespace. That is conservative only with R5's merge-only rule. Say so.
- **N4:** §12's `edits_expected` counts blocks, runs, directives and
  aliases. It leaves out R4 requalifications, which dominate a real run.
  Label it.
- **N5:** kind 25's `context_unit` is the key of the innermost namespace
  opening, not a unit.
- **N6:** a non-clean census (k6) still exits 0. That is fine for a survey,
  but the WP should state it.
- **N7:** policy `stay legacy::in` (a namespace) "names no entity". This is
  a grammar question for the spec.

## Answers

### Q1 Rawness: holds. No wrong answer of this class.

- **Stay set and policy.** The extractor has no such input
  (`extract_facts_from_digest(unit, digest, rule, ownership, classify)`).
  Six different policies on one store all reused the round-0 shards.
- **Observer order.** In `zz_192_two_d`, run with `a.cpp -DX, b.cpp` and in
  reverse, each observer's rows are byte-identical.
- **`-j 1` vs `-j 8`.** `slip migrate survey` on 7 TUs with a shared header
  and mixed `-DFEAT`. Two separate stores are byte-identical except the run
  log's timestamp: blobs, shards, plan, `basis.0`, `census.json` and survey
  meta all match. The report text is identical too.
- **One header, two `-D`.** `src/h.h` gets two blobs, each the TU's view
  with the other arm as a skipped group. The fold's intersection reports
  nothing uncovered, which is correct.
- **`--readonly` change** (`dep` vs `dep, other`).
  - `b.cpp`'s observer is identical.
  - `a.cpp`'s observer changes only in the newly read-only file's kinds
    1, 3 and 5.
  - `a.cpp`'s own blob is unchanged.
- **Content naming.** Blobs are named `content_digest(bytes)`. M6 is killed.
- MF1 makes kind 16 depend on the TU's instantiations. That is still raw,
  but it is wrong per Q2.

### Q2 Per-row correctness

**27 `readonly_refs` is right on all shapes tried:**
- using-declaration and using-only;
- alias;
- ADL found only through per-specialisation rows;
- decltype and template argument;
- read-only macro body, and owned macro expanded in read-only code;
- friend, base, member call;
- dependent `T::sf()`;
- enumerator.

**17 `adl_uses`:**
- Named calls are right for enumerations, scoped enumerations, template
  arguments, bases and pointer-to-member, using Kiln's set.
- Operators are wrong: WA1.

**16 `signatures`:** MF1.

**18 `names` and 20 `shadows`** are right. Covered:
- a nested `outer::acme`;
- a member and a parameter named `legacy`;
- inline `acme::v1`;
- closure edges `acme→acme::v1` and `acme→acme2`.

**19 `root_entities`:** right except SF1 and SF2.

**21/22 `directives` and table** are right for:
- `#include`;
- a header directive;
- a directive in a namespace;
- block scope with its end;
- a directive in a skipped group (no row; it is in kind 25);
- one monotone table.

Wrong: WA2 and WA3. MF2 applies to the counter.

**24 `aliases`:** WA3 and WA4. The WL1 flag is missing (fields proposed in
WA3).

**25 `uncovered`** is right for:
- skipped groups;
- single-level drops;
- unexpanded function-like names;
- the read-only-only flag.

Wrong: WA5.

**A TU Kiln errors on.** No facts are written (`worker.rs:532`, gated on
`errors() == 0`), and the fold refuses an errored observer. The CLI exits 3
with `slip: observer …/bad.cpp has errors: …: use of undeclared identifier
'no_such_thing'`. Correct.

**A `k6_tu_refused` TU.**
- Facts are written.
- The digest's `K6_TU` cause makes the census non-clean:
  `unaccounted.typeview.deducedtemplatespecialization_k6_tu: 15 keys in 1
  observers`.
- The report prints and the CLI exits 0.
- The facts are name-level and do not depend on K6's uncertainty, and the
  plan refuses the TU anyway. Safe today. After WA1's fix, a K6 `Unknown`
  must give `assoc_unknown`.

### Q3 Report

- **Sections and headings.** All 12 are in order with the WP's headings,
  and each was true on my trees:
  - the closure lists `dep/ro.h:2:39 legacy::move_me()`;
  - S1 counts the read-only `ro_decl_only`;
  - S3 follows the policy;
  - uncovered is `none` (each `#ifdef FEAT` arm is parsed by some observer);
  - the census matches `census.json`;
  - movers=11 and stayers=1 match the entities.
- **`pending` placement is exact:**
  - `S4 adl: pending M4-R2` and `list S4: pending M4-R2`;
  - `S5 collision: pending WP-196` and `list S5: pending WP-196`;
  - §4 `pending M4-R1b`;
  - §10 `pending WP-196`.
  - JSON gives `{"status":"pending","package":…}` for §4 and §10.
- **JSON vs text:** the same content except SF4.
- **Policy errors.** Both exit with status 3 and the exact messages:
  - `slip: policy: frobnicate legacy::Rec: unknown entry`;
  - `slip: policy: stay legacy::nothing names no entity` (whitespace is
    normalized).

### Q4 Cost (DEBUG build; release is not allowed here)

**Directive table.** A TU with 1,000 owned directives gives `passes=1`,
1,000 rows and 142,053 fact bytes (about 142 B per directive). MF2 means
the counter proves nothing.

**Rung 1, 5 `lib/Support` TUs.** Settings:
- owned: `llvm/lib/Support`, `llvm/include/llvm/Support`;
- read-only: `include/llvm/ADT`, `llvm-c`, `include/llvm/Config`,
  `build/include`;
- `--from llvm --to mason`, `-j 4`, `SLIP_CORPUS_DIR=/build/slip-helper/corpus`.

**No report was produced:**
- `APInt.cpp` and `CommandLine.cpp` fail at map (C1).
- `StringRef.cpp`, `raw_ostream.cpp`, `Path.cpp`, `Twine.cpp` and
  `StringMap.cpp` map fine, then the fold fails (C2).

The figures below come from their shards and blobs.

| observer | `m4.s0.fact_bytes` | pp tokens |
|---|---|---|
| Path.cpp | 1,264,358 | 390,726 |
| raw_ostream.cpp | 1,141,544 | 376,608 |
| StringRef.cpp | 1,127,420 | 363,724 |
| Twine.cpp | 622,588 | 321,166 |
| StringMap.cpp | 519,495 | 322,278 |

All are under the 2 MB STOP, but `Path.cpp` is at 63% with only Support
owned.

Unique bytes per kind across the store (150 blobs, 5 TUs):

| kind | rows | bytes |
|---|---|---|
| 16 signatures | 45 | 107,824 |
| 17 adl_uses | 32 | 16,220 |
| 18 names | 60 | 29,312 |
| 19 root_entities | 130 | 2,287,719 |
| 21 directives | 7 | 4,048 |
| 23 macro_names | 2 | 656 |
| 25 uncovered | 49 | 45,331 |
| 26 strings_rtti | 2 | 150 |
| 27 readonly_refs | 77 | 1,615,035 |
| kinds 1–6 (for scale) | 341 | 486,940 |

- **Where the bytes go.** Kind 19 is 56% and kind 27 is 39%. Kind 19 is
  written for read-only files too (the spec allows it), and with
  `from = llvm` every ADT entity is a root entity.
- **Risk.** The STOP is at real risk on heavy TUs (`CommandLine.cpp` could
  not be measured).
- **Suggestions.** For read-only files, write kind 19 as keys without names,
  or only for entities that an owned file references. Re-measure rung 1
  after C1 and C2.
- **Time** (wall, debug, `-j 4`, same TUs and roots): survey 10.5 s
  (including the failed fold) vs `slip parse` (the census) 7.5 s, about
  1.4×. The cost guide is "within 10%". This needs a release measurement.
- **Blobs over 200 KB:** none. The largest is 150,963 B.

### Q5 Merge (`ae3d65937..35bdeea58`)

- **Alias ties.** `alias_ties` uses the same qualifier-chain mechanism as
  kind 24, so the two agree, gaps included (WA4).
- **Closure owner.** The survey and 175 disagree: SF2.
- **Section 46** (`pins`, WP-193) is not on this head.
- **Section 47** (`cmdline_skipped`) and 44 are written only for `Verify`
  shards. Survey shards are `Map` and carry `None`.
- The merge's one-line `Shard` literal fix was the only adaptation needed.
  Nothing is lost.

### Q6 Mutants

Each mutant was applied alone and reverted with `git checkout -- <file>`;
the tree was clean afterwards. The order of the killing tests was:
1. `relocate_survey`;
2. `slip_reduce --test survey`;
3. `slip_reduce --test fold`;
4. `slip_cli --test migrate_survey`;
5. `xtask transform --only survey-`;
6. `relocate_fold`.

| # | Mutation | Result |
|---|---|---|
| M1 | read-only user of a mover not reported (`survey.rs:888`, `&& false`) | killed: `slip_reduce::survey::closure_reports_readonly_user_of_mover_not_stayer` |
| M2 | S2 listed though defined (`fold.rs:863`, drop `!all_defined`) | killed: `slip_reduce::survey::s2_defined_in_another_observer_is_not_listed` |
| M3 | uncovered range reported though one observer parsed it (`survey.rs` `ingest_uncovered`: no intersection, first observer's ranges kept) | killed: fixture `migrate/survey-uncovered` (the unit test `uncovered_range_parsed_by_one_observer_is_not_reported` does not kill this variant) |
| M4 | directive table rebuilt per directive (`survey_directives.rs`, call the builder in the directive loop) | **SURVIVED** (MF2) |
| M5 | map-side filter (`survey_names.rs`, skip root entities not defined here) | killed: fixtures `survey-declared-never-defined`, `survey-estimate`; **not** by `raw_fact_invariance_all_13_survey_kinds` as the landed brief says (MF3) |
| M6 | blob named by something else (`mod.rs`, `content_digest(&bytes[1..])`) | killed: `relocate_survey::raw_fact_invariance_all_13_survey_kinds`, `survey_directive_table_one_pass` |
| O1 | kind 27: per-specialisation read-only refs dropped | **SURVIVED** |
| O2 | kind 21: `reached` always empty | **SURVIVED** |
| O3 | kind 24: `reached` always empty | **SURVIVED** |
| O4 | kind 25: unsubstituted-arg ranges dropped | **SURVIVED** |
| O5 | kind 20: function scope written as `Other` | **SURVIVED** |
| O6 | kind 17: operator `assoc_unknown` forced false | **SURVIVED** |

### Q7 Regressions (unfiltered, debug): all green

| Test | Result |
|---|---|
| `slip_refactor --lib` | 10 ok |
| `relocate_fold` | 37 ok, 1 ignored |
| `slip_reduce --test survey` | 5 ok |
| `slip_reduce --test fold` | 43 ok |
| `slip_cli --test migrate_survey` (the only `migrate*`) | 1 ok |
| `slip_model --test sections` | 56 ok |
| `relocate_survey` | 2 ok |
| `cargo xtask ci --step transform` | ok: 131 passed, 0 failed, 1 skipped (case-insensitive volume), 200 xfail; 82.9 s |

## Corpus blockers in WP-175 code (route to 175's owner)

### C1: kind 3 `overlapping_members` from an elaborated type in a friend's parameter (map)

`Alignment.h` has `friend struct MaybeAlign;` and then
`friend unsigned encode(struct MaybeAlign A);` inside `struct Align`. This
fails `APInt.cpp` and `CommandLine.cpp`:
`member spans 1430..4148 and 1965..1982 overlap`.

**Standalone reproduction** (owned `a.cpp`, `slip migrate survey --from legacy --to acme`):
```cpp
namespace legacy { struct A { friend struct MB; friend unsigned enc(struct MB a); }; struct MB {}; }
```
- Result: `unit_unknown: overlapping_members: … spans 19..84 and 68..77`.
- Without `friend struct MB;` it passes.
- Likely fix: take the members span only from a declaration whose
  lexical context is the namespace.

### C2: fold `unit_unknown` for a hidden friend in a read-only class template

Every Support TU fails with
`owned stay-set unit 37d504fd… is not in any members fact`. The unit is
`llvm::detail::enumerator_result<…>::friend … get(…)` from
`ADT/STLExtras.h:2268`, which is read-only.

**Standalone reproduction** (`--readonly dep`):
```cpp
// dep/e.h
namespace legacy { template<class T> struct R { friend int get(const R&) { return 0; } }; }
// src/a.cpp
#include "dep/e.h"
namespace legacy { int fa() { return 0; } }
```
- Result: `slip: fold: unit_unknown: owned stay-set unit b56990d7… is not in
  any members fact`, status 3.
- The same friend in a non-template class passes.
- Cause: the key reaches the stay set with no entity info
  (`fold.rs:1012-1022`), probably by S7 from the read-only template. So
  `dep_in_every_observer` is false and the WA3 guard fires.
- Impact: any dependency with a class template that has a hidden friend
  (every std-like library) blocks the survey and the plan.

## For Kiln

None. Kiln's written refs, qualifier links, per-specialisation rows, ADL
sets and pp origins carry everything each fix needs.
