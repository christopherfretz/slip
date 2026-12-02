# Design 180r3: Slip stops modelling the macro stack; three refusals stand in until Kiln's shadow

(Fable design revisit 3 of WP-180, 2026-12-01. Supersedes design 180r2 §4 (P1b, W1–W4, H1–H4), its P1b rows in §6 and §7. 180r2 §1 (variant family, F1), §2, §3, §5 and P3/P4 stand. New clang 19 proofs are in `.build/design-180r3/cxx/` with `proofs.txt`; the implementer's A, B, C proofs stay in `.build/impl-180-p1b/cxx/`.)

## 0. Verdict

1. **P1b as designed is dropped.** Its hazard (H1–H4) was a second, smaller model of the same thing, and it was wrong in two ways: it needed an expansion row to see a mention (A has none), and its effect reached only names with a stack event (B and C change a name with none).
2. **A much smaller interim, P1c, is worth one package, with a hard cap.** It is not a rule over the macro stack. It is Slip declining three subjects until Kiln answers them: any name that has a stack event, any builtin whose value is state, any computed include in read-only text. It **deletes** rule (d′), interims (A) and (B) and the counter rule from the walk. Net code goes down.
3. **A, B and C are covered by Kiln's shadow as designed** (Kiln confirmed: §7.1 M1, §7.2 `dir_taint`, §7.6 world-unknown). P3 on the shadow remains the destination. Slip does **not** ask Kiln for a record of non-expanding mentions in text.
4. **Slip does ask Kiln for three things** (§4): a decision-level bit on rows (so a mention that leaves no read on a row cannot be missed), the A/B/C shapes as goldens and fuzzer shapes in 3906b, and a ruling on a hole I found in the shadow design itself (**D**, a hidden `_Pragma("once")`, clang 0 / 1).
5. **Limit (vi) is extended today** by a claims-only commit naming A, B, C and D (§6.1), whatever happens to P1c.
6. **Risk to the LLVM migration: none found.** The ingredients of every i, j, A, B, C case are absent from the read-only text of that run (§1.2, by grep).

## 1. Q1: is an interim still worth building?

### 1.1 Why P1b failed, and what follows

180r2 §4 argued "a shadow binding can differ only through H2, H3, H4, or a hidden stack event". Two steps of that were false:
- **It keyed on records of things that happened here.** A mention that does not expand here (A) leaves no row. The same is true of j2 (handled there only by luck of H3 being position-free).
- **It limited the effect to names with stack events.** A diverging include (B, C) is unknown text: it can `#define` anything.

Both are the failure 180r2 §2 already described for (A): Slip deriving the dependency's state from records. Any interim that keeps a *model* will keep failing. So the only interim I accept is one that holds **no state about what the dependency's build does**: it refuses on the *presence of an ingredient* in this unit.

### 1.2 Risk to the migration (measured in this container)

Every known wrong answer (limit (vi), j1–j5, A, B, C) needs one of three ingredients **in read-only text or on a name read-only text reads**:

| Ingredient | glibc + libstdc++ 14 (`/usr/include`, without `c++/v1`) | clang builtin headers | libc++ `v1` |
|---|---|---|---|
| `push_macro` / `pop_macro` | 0 files | CUDA/HIP wrappers only | 2 files (`__undef_macros` idiom) |
| computed `#include` (operand starts with an identifier) | 0 | not checked | 0 |
| `#if`/`#elif` reading `__COUNTER__`, `__LINE__`, `__INCLUDE_LEVEL__` | 0 | 0 | 0 |

LLVM's own tree has one file with stack events (`llvm/DebugInfo/CodeView/CodeViewRegisters.def`), and it is owned. Generated headers are `--rebuilt`.

- **LLVM on libstdc++/glibc:** A, B and C cannot occur. No ingredient exists in the read-only text.
- **libc++ as a read-only dependency:** stack events on `min`, `max`, `move`, `erase`, `refresh`. Already barred until K1–K3 (180r2).
- **The operator's real codebase:** plausible. Boost's `#include BOOST_USER_CONFIG` with an owned definition is exactly B. The Windows SDK and MFC use `push_macro`. This is the argument for not leaving them as silent wrong answers for long.

### 1.3 Time until P3

Kiln's 3906a is in review round 4 and has not landed. Useful precision needs steps 1, 2, 5 and 6 of Kiln's plan (3906a, 3906b, 3907, 3908); Kiln measured step 1 alone at 82–99% `Indirect` on real headers. Then a pin move, P3 at neon and an independent review. I estimate **one to two weeks**, with real variance: the shadow is itself a churning unit.

### 1.4 Decision

Build P1c, because:
- every wire **only adds hits** (monotone), so it cannot create a wrong answer;
- it **removes** the stack model, which is where every wrong answer of reviews g, h, i and this handback lived;
- it costs **0 refusals on LLVM** by the table above (to be measured; a stop condition);
- it is one implementer session and one review.

Bounded by:
- **One fix round at most.** If the independent review finds a wrong answer inside F1 that is not a named limit below, P1c is abandoned unmerged, limit (vi) (§6.1) stands, and nothing more is built before P3. No revisit 4.
- **Skip rule.** If Kiln main holds 3906b, 3907 and 3908 when a seat frees for P1c, skip P1c and brief P3.

If the coordinator would rather spend no seat on this, the fallback is §6.1 alone. That is honest and costs nothing; it leaves the known wrong answers accepted for the one to two weeks.

## 2. Q2: the interim P1c, exactly

### 2.1 Records read (all exist at pin `49015a109`)

- `PpRecord::stack_events()`: `StackEvent::name` only (through the stream's `Push`, `Pop`, `PopUnmatched` events). Never `kind`, `push_of`, `exp()`, order or depth.
- `reads(ReadOwner::Cond(c))`: name, definition, and for an `Expanded` read whether its definition is Kiln's builtin `__COUNTER__`, `__LINE__` or `__INCLUDE_LEVEL__` (by definition, never by spelling; the test `counter` already uses for `__COUNTER__`).
- Inclusion rows: `IncOutcome` (`SkippedGuard { def }`, `Malformed`), whether `reads(ReadOwner::Inc(i))` is empty, and the row's includer context (`row_ro`, as today).
- `defs()` with file and end, as today.

No new Kiln record. No position is used by G1–G4 beyond what rule (2) (a)–(c), (e) already use.

### 2.2 The wires

All four are inside or beside the one predicate `read_hits`, which already feeds both refusal and influence. That is required: a hit must also make the taken group influenced.

- **G1, evented names.** A name is *evented* when the unit has any `push_macro` or `pop_macro` of it: any file, `#pragma` or `_Pragma`, matched or not. Computed by one pre-pass before the walk. **Every read (`Tested`, `Expanded`, `Left`) of an evented name by a condition is a hit, and never exempt.**
  - The walk's `Push`, `Pop` and `PopUnmatched` arms become no-ops. Deleted: `Saved`, `Name::pop`, `pop_unmatched`, `mark_unfaithful`, `stack_class`, `tainted`, `cmdline_tainted`. They only ever changed the reads of evented names, which are now all hits.
  - Why sound under F1: F1 says a hidden stack event matters only for a name with a visible one. Every such name is a hit wherever it is read. Visible events that the variant lacks (owned, influenced, swallowed as an argument, with an owned-chosen operand) are on evented names by definition.
- **G2, state builtins.** A condition's read of the builtin `__COUNTER__`, `__LINE__` or `__INCLUDE_LEVEL__` is a hit, always. Replaces rule (f): `Counter` events, `counter_chains` and the `Counter` arm are deleted (as 180r2's W1; `__INCLUDE_LEVEL__` is added, proof `il/`).
- **G3, computed includes.** If the unit has an inclusion row (`#include`, `#include_next`, `#import`) **in a read-only context** that has at least one read, or whose outcome is `Malformed`, the unit is refused: rule (2)'s cause, naming the directive's `file:line`, with rule (2)'s deferral. One pre-pass; no position; the operand is **not** judged. `#embed` is not in the family: it carries no state.
  - Why not judge the operand's reads (the implementer's suggestion): that trusts the walk's model for a decision whose consequence is "anything". Coarse is the point.
  - Why refuse the unit rather than "every judged read is a hit": an unknown file can define a name tested by `#ifdef` of an undefined name with no earlier definition, and guard skips would all be hits anyway. The unit is the honest granule.
- **G4, guard skips (was W3).** Per name the walk keeps a sticky bit `ever`: set when the name is evented, when a `#define` of it is owned or influenced, or when an `#undef` of it is owned or influenced. Never cleared. After the walk, a `SkippedGuard` row in a read-only context whose skipped file is read-only, and whose guard name (from `IncOutcome::SkippedGuard { def }`; the implementer confirmed this record) is `ever` or is not a name the walk knows, refuses the unit as G3 does. Guard names join the tracked names.
  - Position-free on purpose. Placing a skipped inclusion in the walk's order was a failure class (`unordered`, `w01`).

Kept unchanged: rule (2) (a), (b), (c), (e); the judged-group selection; the own-file exemption; the cannot-place rule; the command-line count (now never reached by an evented name).

### 2.3 What closes what

| Case | Wire |
|---|---|
| i01, i01b, i03, i09, i10, i14, i14b, i14c, j2, j3 | G1 |
| **A (a), A (c)**; A3 (`#pragma push_macro(OWN_P)`, ignored here); U4 (only a pop is visible) | G1 |
| Kiln's r1 (a push swallowed as an argument), r9 (`NotEvaluated` `#elif`) | G1 |
| i02, i04, i06, i07, i07b; Kiln's r2; IL | G2 |
| j5, **B (f)**, **C (e)**; B3 (operand defined under an influenced group); Kiln's r7 (`Malformed`) | G3 |
| i08, i08b, and i08b with no later `#if` | G4 |
| A2 (`#if OWN_P`, function-like, no `(`) | none needed: Kiln records a `Left` read with the owned definition. Expected refused on main today; pinned by a test. **If it is accepted, stop.** |

### 2.4 Named over-refusals (same answer in both builds, refused until P3)

- Any judged read of an evented name where nothing owned is near: r03, o2 (an owned bracket alone), h01–h03b, g06a, g06c, h07 (were counted), i15, a1, the `w01f` control, k1–k4 (were to be counted), h05–h05f, r07.
- Every `__COUNTER__`, `__LINE__`, `__INCLUDE_LEVEL__` read in a judged condition: c3, h08, i05, i05b, i05c, i17.
- **Any unit that enters read-only text with a computed include**, whatever the operand (Boost.Preprocessor iteration, FreeType's `#include FT_FREETYPE_H`). This one is wide outside LLVM.
- A read-only header whose guard was ever defined or undefined by an owned or influenced directive: every later guard skip of it.
- libc++ as a read-only dependency: unchanged from 180r2.

### 2.5 Named residuals (accepted, known wrong; pinned by tests; in the spec)

- **j1** (F1): push and pop both hidden in owned macros.
- **J1B** (F1, new proof `j1b/`): `#pragma push_macro(OWN_S)` … `#pragma pop_macro(OWN_S)` in read-only text, where the dependency's `OWN_S` names a macro with no other stack event. The pragmas are visible; the name is not. Kiln's Stacked mode gives `None` too.
- **D** (new proof `d/`): an owned macro mentioned in an unguarded read-only file that is included twice. In the dependency's build the macro runs `_Pragma("once")`, so the second inclusion is skipped there and entered here (0 / 1). Not a stack event, so F1's text does not excuse it; I class it with j1 (the dependency's hook must run a state pragma). **Kiln's design has the same hole** (§4, KQ-D).
- **Limit (ii)** as it stands: a skipped group holding a `#define`, `#undef` or `#line`, or a `push_macro`/`pop_macro` of a name with no visible stack event; `import` in a skipped group. Closed by K3.
- Once state other than D: a volatile `#import` of a read-only file (Kiln's r5); covered by limit (iv) when owned code makes the entry, and by the extended G4 when an influenced group does (P1c fix round WA-1: `g4_once_ev`, `g4_import_ev`, `g4_once_own`).
- Counts: L1, L2, L4, L5, L6.

### 2.6 The inspection argument

Kiln's design (§14) lists every way a shadow can differ. Each has a counterpart here or a named limit:

| Kiln's source of divergence | Here |
|---|---|
| a volatile directive | rule (2) (a), (c): unchanged, review i confirmed |
| influenced control | rule (2) (b), (e): unchanged |
| a mention → havoc on stacks | G1 (F1) |
| a mention → `__COUNTER__` | G2 |
| a mention → taint window | its only effects are stack events (G1), the counter (G2), once (D; and G4 for a once or import skip after an influenced entry, P1c fix round) |
| a mention in an include operand → world-unknown | G3 |
| a mention in a `#line` operand; line state | G2 (every `__LINE__`, `__FILE__`, `__FILE_NAME__` read; `__BASE_FILE__` for a `#line` in the main file; P1c fix round WA-2) |
| a diverging skip decision | G4 (guard skips; once and `#import` skips of a file an influenced inclusion entered, P1c fix round WA-1); once otherwise: residual D, limit (iv) and ledger row 89 (a skip from an owned context; a `#pragma once` under an influenced group; P3) |
| a diverging `Entered` (Kiln's F5) | (c): the guard's `#ifndef` tests a name an owned directive ended |
| skipped groups of a diverged conditional (K3) | with an inclusion: rule (2) itself; otherwise limit (ii) |
| `__INCLUDE_LEVEL__` | G2 |

**What was run and what was read.** Through Slip on main: only A(a), A(c), B(f), C(e) (the implementer's probe). Through clang 19: every case with a proof file. "Accepted on main" for A3, U4, B3, D, J1B, IL and the Kiln r-cases is by reading `macro_walk.rs`; the tests settle it, and an unexpected "refused" there is not a stop.

I did not re-audit rule (2) (a), (b), (c), (e). The claim is: P1c is sound under F1 **if those four are**, minus the residuals of §2.5.

On the handback's remark that the 180r2 fallback "misses (a) and (c)": as written, both have literal stack events of `M`, so G1 refuses them. What no rule of this kind catches is the same shape with no visible stack event of `M` at all. That is j1.

## 3. Kiln's side: does the shadow cover A, B, C?

Yes, all three, by design and per Kiln's answer:
- **A:** M1 is before the `peek_lparen` test, so a hot function-like name without `(` is a mention; argument substitution reaches M1 or M5. 3906a: world-unknown (stand-in). 3906b: havoc and the window.
- **B:** a mention in an include operand sets `dir_taint`, hence world-unknown whatever the outcome.
- **C:** the stable pop under an unknown shadow stack makes `HDR` hot; then as B.

**Should Slip ask for a row for the function-like-without-`(` mention?** No, not as a record of text. P3 never looks at mentions; the havoc is Kiln's. A row would only invite Slip to rebuild H2. What Slip needs instead is that a mention **in a decision's operand** cannot be invisible on that decision's row (KR-1 below).

## 4. Q3: requests to Kiln (ready to send)

```
KR-180r3 (adds to KR-180r2; nothing here needs the thaw to be read)

KR-1 [P0, with 3906b or 3907] A decision-level divergence bit.
 PpRecord::diverged(owner: impl Into<ReadOwner>) -> bool
 = your own sh_div (Cond) / decision_div (Inc), stored one bit per row.
 Why: 12.2 says "a row diverges iff one of its reads is not None", but
 7.2 makes a row diverge by dir_taint, and a mention need not leave a
 read on the row. Slip judges rows. Today:
  - Cond: a function-like macro left without "(" is a Left read with its
    definition (rec_next), so the bit is there once it carries `pending`;
  - Inc: "identifiers left after expansion are not reads". K2 adds hot
    Left reads for M2/M3; a hot function-like name left (M1) is not
    listed. `#include OWN_P` with `#define OWN_P(x) x` in a volatile file.
 With diverged(), Slip's rule is: hit = any read not None, or diverged().
 If you prefer to guarantee "every mention in an operand leaves a read
 on the row" instead, say so and add the M1-left case to K2; we then
 need no new accessor.
 We do NOT ask for a row for non-expanding mentions in text.

KR-2 [P0, 3906b] Goldens and fuzzer shapes. Layout as your section 15
 (own/ volatile, dep/ stable). Expected on the last #if: Indirect.
 A(a)  own: #define OWN_P(x) x
       dep: #define M 0 / push M / #define M 1 / push M / int (OWN_P);
            / pop M / pop M / #if M
       clang 19: 0 here; 1 with -DOWN_P='_Pragma("push_macro(\"M\")") q'
 A(c)  the same with  #define RO_ID(x) x  and  int RO_ID(OWN_P);
 A2    dep: #if OWN_P            (0 | 1 with -DOWN_P=1; the row's read)
 A3    dep: #define M 0 / push M / #undef M / #define M 1 /
            #pragma push_macro(OWN_P) / #undef M / #define M 2 / pop M /
            #if M == 1           (0 | 1 with -DOWN_P='"M"')
 U4    dep: #define M 0 / int (OWN_P); / #undef M / #define M 1 /
            #pragma pop_macro("M") / #if !M      (0 | 1, push hidden)
 B(f)  own: #define OWN_HDR "b.h";  dep: #include OWN_HDR / #if !FEATURE
       b.h: #define FEATURE 1; the variant includes an empty a.h (0 | 1)
 B3    dep: #if OWN_X / #define HDR "b.h" / #else / #define HDR "a.h" /
            #endif / #include HDR / #if !FEATURE          (0 | 1)
 C(e)  dep: #define HDR "a.h" / push HDR / #undef HDR / #define HDR "b.h"
            / push HDR / #include "../own/shift.h" (one push of HDR) /
            pop HDR / pop HDR / #include HDR / #if !FEATURE   (0 | 1)
 Fuzzer generator: volatile function-like macros mentioned in stable
 text without "(", bare and as an argument of a stable macro, and in
 #if, #include and pragma operands; rebinding them object-like.

KQ-D [P0, question, then 3906b] A hidden _Pragma("once").
 dep/twice.h:  OWN_HOOK / #ifndef SEEN / #define SEEN 1 / #else /
               #define SECOND 1 / #endif
 dep/dep.h:    #include "twice.h" / #include "twice.h" / #ifndef SECOND
 clang 19: hidden text absent here (OWN_HOOK empty), present with
 -DOWN_HOOK='_Pragma("once")'.
 7.5 says the once mark needs no rule in havoc because 10.3 handles it.
 We do not see how: havoc does not put the file in once_div, so the
 second inclusion's Once read is None, its instance is clean, and
 `#ifndef SECOND` reads None. Is that a wrong None? The cheap rule is:
 a mention in stable file F inserts F into once_div. Or name it under S
 with j1. Either way please pin it as a golden in both modes.

KQ-J1B [P1, question] A literal stack pragma with a tainted operand.
 dep: #define M 0 / #pragma push_macro(OWN_S) / #undef M / #define M 1 /
      #pragma pop_macro(OWN_S) / #if !M     (0 with "X" | 1 with "M")
 Under Stacked, M has no stack event you can see, so `#if !M` is None.
 Unlike j1 the pragmas are visible. Would you treat a stack pragma under
 dir_taint as All-mode for that one site (rare, so cheap)? Pin either way.

Still wanted from KR-180r2, unchanged: K2 = 3907 before any P3 that
judges inclusion rows; i08b with no later #if.
```

## 5. Q4: packages

| # | What | Who | When |
|---|---|---|---|
| C1 | Claims-only commit: limit (vi) names A, B, C, D, J1B (§6.1). Archive both `cxx/` folders as `refs/archive/design-180r3`. Land this design as `docs/design/notes/180r3-*.md` | coordinator | today |
| KR | Send KR-180r3 (§4) | coordinator | today |
| P1c | §2, tests and mutants below, spec §6.2, ledger | Opus implementer here (trusted base). Reuse worktree `wp-180-p1b` and its target dir | next free seat, subject to the skip rule |
| R | Independent Opus review of P1c. Brief names: the bug class, "no second reader", "fix-up infrastructure", and "any state about the dependency's build kept in Slip" as defect classes | Opus reviewer | after P1c |
| K | 3906a, 3906b (+KR-2, KQ-D), 3907 (+KR-1), 3908, 3910 | kiln-helper | its order |
| P3 | As 180r2 §6, plus: hit also on `diverged()` (or per KR-1's answer); canonical volatile paths; delete G1–G4 with `macro_walk.rs` | neon, independent Opus review | pin holds 3906a/b, 3907, 3908 |
| P4 | Counts on params | neon | pin holds 3909 |

**Bug class** (commits, handback, review): *an event only the dependency's build runs, which changes a judged decision in read-only text.*

**P1c deliverables.**
1. `macro_walk.rs`: G1 (pre-pass, `read_hits`, no-op stack arms, the deletions of §2.2), G2, `ever`, the G3 and G4 results in `WalkResult`. The module comment states: the walk holds no model of the macro stack or the counter.
2. `slip_kiln/src/inclusions.rs`: read flags for `__LINE__` and `__INCLUDE_LEVEL__`; the G3 fact per inclusion row (has reads, or `Malformed`) and the `SkippedGuard` guard name; guard names tracked; drop `Counter` events and `counter_chains`. Drop `StackVia`, detector (B) (`operand_macro`, `StackMark`, `DirExp`) and the `push_of` call **if** nothing else reads them and it is a pure removal; then ledger row 72 closes. Otherwise leave them and say so.
3. Digest: G3 and G4 hits refuse through rule (2)'s cause and deferral, naming the directive.
4. Spec (§6.2) and `spec/landed/verify/WP-180.md` §14.

**Stop conditions (report, do not patch).**
- Any new refusal on LLVM `lib/Support` or `lib/IR` (`relocate llvm::detail => :: zzdetail`, `-j 8`): report the site and the wire.
- A2 is accepted on main.
- A wire needs an order, a depth, a stack content, or a Kiln fact not listed in §2.1.
- A test flips that is not in §2.4.
- You find a wrong answer inside F1 that §2.5 does not name.

**Tests** (permanent, non-`zz`, `crates/slip_digest/tests/rules.rs`; each with its clang result in a comment; sources from `refs/archive/review-180i`, `.build/design-180r2/cxx/`, `.build/impl-180-p1b/cxx/`, `.build/design-180r3/cxx/`):

| Test | Cases | Now (main) | P1c | P3 |
|---|---|---|---|---|
| `wp180r3_evented_name_read_refused` | i01, i01b, i03, i09, i10, i14, i14b, i14c, j2, j3, A(a), A(c), A3, U4, Kiln r1 | accepted (wrong) | refused (G1) | refused |
| `wp180r3_evented_name_tested_left_or_chained_refused` | `#ifdef M`, `defined(M)`, `#define FOO M` + `#if FOO`, M evented, with an A(a) body | accepted | refused (G1) | refused |
| `wp180r3_evented_read_influences_its_taken_group` | `#if M` taken, defines `FEATURE`; `#if !FEATURE` hides | accepted | refused | refused |
| `wp180r3_state_builtin_reads_refused` | i02, i04, i06, i07, i07b, IL, Kiln r2; i05, i05b, i05c, i17 | mixed | refused (G2) | i05*, i17 not refused |
| `wp180r3_computed_include_in_ro_context_refused` | j5, B(f), B3, C(e), Kiln r7 | accepted (wrong) | refused (G3) | refused |
| `wp180r3_computed_include_controls` | a computed include in an owned file entering a read-only header: not refused. A read-only computed include with a clean read-only operand: refused | not refused / not refused | not refused / **refused** (over-refusal) | not refused / not refused |
| `wp180r3_guard_skip_of_disturbed_guard_refused` | i08, i08b, i08b without a later `#if`, an owned `#define` of the guard between a read-only `#undef` and the second include; control: a clean guard skip | accepted; control not refused | refused (G4); control not refused | refused; control not refused |
| `wp180r3_function_like_left_in_condition_refused` | A2 | refused (expected; else stop) | refused | refused |
| `wp180r3_interim_over_refusals` | r03, o2, h01–h03b, g06a, g06c, h07, i15, a1, `w01f` control, k1–k4, c3, h08 | not refused or counted | refused | per 180r2 §3 and §7 (k1 `[PROLOGUE]`, k4 `[A]`, k2 `[ID]`, k3 `[S]`) |
| `wp180r3_f1_residuals_accepted` | j1, J1B, D | accepted | **accepted** (named) | j1, J1B per Kiln's mode; D per KQ-D |
| `wp180r3_skipped_group_limit_ii` | i10 with no stack event in the unit; a skipped `#define` controlling a later skip | accepted | accepted (named) | refused (K3) |
| `wp180r2_ms_pragma_fails_closed` | i16 | parse fails | same | same |

Existing tests that flip are exactly the §2.4 list; each is listed in the handback.

**Mutants** (each killed by a named test above):
- U1 G1 off.
- U2 G1 only for `Expanded` reads.
- U3 G1 refuses but does not influence the taken group.
- U4 the evented set built from pushes only (case U4).
- U5 G1 exempt for the own file.
- U6 G2 ignores `__LINE__`; U7 G2 ignores `__INCLUDE_LEVEL__`.
- U8 G3 off; U9 G3 only when the operand's definition is not read-only (reopens C(e), B3); U10 G3 ignores `Malformed`; U11 G3 fires in an owned context (must flip the control).
- U12 G4 off; U13 `ever` cleared by a clean `#define`; U14 G4 applies to owned skipped files (must flip a tainted-file fixture).
- P1's mutants on (a), (b), (c), (e) stay killed. Those on (d′), interims (A)/(B) and (f) go with the deleted code; table which.

**Measure:** as the P1b brief (LLVM `lib/Support`, `lib/IR`, main against head: refusals by cause, verified/mismatch, wall, RSS). The libc++ scan measurement is dropped; there is no scan.

## 6. Q5: spec text

### 6.1 Now (C1, claims only; no code)

`spec/verify.md` §2.1 limit (vi): replace "(known wrong answers until P1b, design 180r2)" with "(known wrong answers; design 180r3)", and append before "The dependency was compiled":

> It also accepts: an owned function-like macro named in read-only text without `(`, which the dependency's build may bind to an object-like macro that runs a stack event (`A`: `v_fl`, `v_flc`; no expansion is recorded here); a computed `#include` in read-only text whose operand an owned macro chose, or an unfaithful `pop_macro` restored, or an influenced directive defined, entering a file that defines a macro with no stack event (`B`, `C`: `depf`, `dep`, `b3`; `j5` generalised); and, outside F1's wording, an owned macro in an unguarded read-only file included twice, which the dependency's build may bind to `_Pragma("once")` (`D`), and a `push_macro`/`pop_macro` pair whose operand an owned macro chose, naming a macro with no other stack event (`J1B`). Clang 19 proofs: `refs/archive/design-180r3`.

§9.2 (g): replace "known wrong answers until P1b, design 180r2" with "known wrong answers; design 180r3", and append: "; an owned function-like macro named without `(` (`A`), a computed `#include` whose operand diverges entering a file that defines a macro with no stack event (`B`, `C`), a hidden `_Pragma("once")` (`D`) and an owned-chosen stack operand naming a macro with no other stack event (`J1B`) are accepted too."

### 6.2 With P1c

§2.1 rule (2):
- Before (a), insert 180r2 §1 as the definition: "*The dependency's build* is any variant: …(V1)–(V4)… *F1*: a stack event only a variant runs matters only for a name that has a `push_macro` or `pop_macro` in this translation unit, and for `__COUNTER__`."
- In (b), delete from "or, until Kiln WP-3894 records" to "chooses the name (`wp180r_rule2_pragma_operand_from_owned_macro_refused`)".
- In (c), delete "or when a `pop_macro` is unfaithful (d′)" and "or a faithful `pop_macro` restoring a state where it was clear".
- Replace (d′) whole with:
  > (d) **the walk holds no model of the macro stack.** A name is *evented* when the translation unit has any `push_macro` or `pop_macro` of it, in any file, by `#pragma` or `_Pragma`, matched or not. Every read of an evented name by a condition (tested, expanded or left) is a hit, and is not exempt for the condition's own file (`wp180r3_evented_name_read_refused`, `…_tested_left_or_chained_refused`, `…_influences_its_taken_group`).
- Replace (f) whole with:
  > (f) a condition's read of the builtin `__COUNTER__`, `__LINE__` or `__INCLUDE_LEVEL__` (Kiln's builtin definition, never a spelling) is a hit (`wp180r3_state_builtin_reads_refused`).
- After (f), add:
  > (g) **computed inclusions.** If an inclusion directive in a read-only context has a macro-expanded operand (its row has a read) or is malformed, `<order>` is indeterminate with this rule's cause naming the directive: the dependency's build may enter another file (`wp180r3_computed_include_in_ro_context_refused`). The operand is not judged. (h) **guard skips.** A name is *disturbed* when it is evented or an owned or influenced directive ever defined or undefined it. If an inclusion of a read-only file in a read-only context is skipped by its guard and the guard macro is disturbed, `<order>` is indeterminate likewise (`wp180r3_guard_skip_of_disturbed_guard_refused`). Both are decided without positions.
- Limit (vi) becomes:
  > (vi) **events only the dependency's build runs**, under F1: closed by (d), (f), (g), (h) at the price of these over-refusals, until the rule moves onto Kiln's shadow preprocess (design 180r2, P3): every judged read of an evented name (`r03`, `o2`, `h01`–`h03b`, `g06a`, `g06c`, `h07`, `i15`, `k1`–`k4`); every judged read of `__COUNTER__`, `__LINE__`, `__INCLUDE_LEVEL__` (`c3`, `h08`, `i05`, `i17`); every translation unit that reaches a computed inclusion in read-only text; every guard skip of a disturbed guard (`wp180r3_interim_over_refusals`). **Known wrong answers that remain** (`wp180r3_f1_residuals_accepted`): a push and its pop both hidden in owned macros (`j1`); a `push_macro`/`pop_macro` pair whose operand an owned macro chose, naming a macro with no other stack event (`J1B`); an owned macro that the dependency's build binds to `_Pragma("once")` in a file included twice (`D`).
- Limit (iii): U2, U3 and "through a clean `push_macro`/`pop_macro` pair" leave the count (such groups are refused); "Until Kiln WP-3894 … (interims (A), (B)) rather than counted" becomes "A group whose condition reads an evented name is refused by (d), not counted". L3 keeps "also a rule (2) limit" but points to (f).

§9.2: (b)'s parenthesis on `push_macro`/`pop_macro` pairs and `__COUNTER__` (`g06a`, `g06c`, `h01`–`h03b`, `h08`) moves to "refused by §2.1 (d), (f)"; (g) is replaced by §2.1 (vi)'s new text, shortened to its two sentences.

`spec/landed/verify/WP-180.md` §14: add "P1c, design 180r3: the stack model and the counter rule are removed; (d), (f), (g), (h)".

Ledger: row 72 closes if detector (B) is removed; no new row (P1c reads no stand-in).

## 7. Q6: for the operator, in three lines

- The interim that was briefed had wrong answers before any code; it is dropped. Kiln's shadow preprocess already covers the three new classes by design, and Slip moves onto it as planned (one to two weeks out).
- Until then, one small package makes Slip refuse instead of reason wherever a macro stack, `__COUNTER__`/`__LINE__` or a computed include is involved in read-only text, and deletes Slip's stack emulation. None of these occur in LLVM's read-only headers, so the migration run is unaffected; a Boost-style dependency would be over-refused.
- Three corner cases stay accepted and named (all need the dependency to bind our hook macro to a state-changing pragma); one of them is also a hole in Kiln's design, sent to Kiln today.
