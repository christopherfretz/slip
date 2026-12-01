# Design 180r2: the dependency's preprocessing is Kiln's question

(Fable design revisit 2 of WP-180, 2026-12-01. Supersedes design 180r §1 to §4 and §6 P2. New clang 19 proofs `j1`, `j2`, `j3`, `j5` are kept in the coordinator's workspace with `proofs.txt`.)

**Operator decisions (2026-12-01):** F1, not strict havoc ("at a certain point we have to assume the build is coherent"). Generated build-tree headers are declared `--rebuilt`: yes.

## 0. Verdict

1. **Slip stops keeping a rule over records.** Kiln gets one new feature, a *shadow preprocess*: while it preprocesses, it also tracks the macro state the translation unit would have without the owned files' directives, and marks every read whose answer could differ. Slip only asks "did this decision read something that diverges?".
2. **Design 180r failed for a structural reason, not for a missing rule.** It never defined "the dependency's build". "Exact" therefore had no referent, and each review found another thing that build could do. This design defines the family of builds (§1) and states every claim against it.
3. **One decision is the operator's** (§1, F1 or strict). I recommend F1.
4. **P1 merges now** after a claims-only commit (§5). A small Slip package, P1b, closes every review-i case with coarse tripwires at the current Kiln pin (§4). The Kiln feature then replaces P1, P1b and `macro_walk.rs` whole (§6).
5. **WP-3894 and WP-3893b should be cancelled** if not already built: the shadow needs neither. WP-3876 is unrelated and unchanged.

Three new wrong-answer classes found while writing this, all accepted by P1 by reading its code (clang proofs in `cxx/proofs.txt`; not yet run through Slip):
- **j2:** an owned `#undef` of a read-only macro, whose name the read-only text then mentions. Here it is a plain identifier, so there is no expansion row at all; the dependency's build expands a `_Pragma` push (0 / 1).
- **j3:** clang runs `_Pragma` inside an `#if` operand. `#if OWN_F` in read-only text is a stack event in the dependency's build when `OWN_F` holds one (0 / 1). P1 treats a condition read only as influence on the group's directives.
- **j5:** `#include OWN_HDR` in read-only text enters a different file in the dependency's build (0 / 1); same class as g10, on the refusal side.

## 1. What "the dependency's build" means (the variant family)

Files are *volatile* (not read-only by path: owned or rebuilt) or *stable* (read-only by path). A **variant** of a translation unit is a preprocessing of the same stable text in which:

- **(V1)** no directive of a volatile file takes effect (no `#define`, `#undef`, stack event, `#line`, `__COUNTER__` use);
- **(V2)** every stable instance entered here is entered (limit (iv), unchanged);
- **(V3)** wherever stable text reads a name whose binding here differs from the binding under V1, that name may be bound to **anything** (the dependency defines its own hooks). "Reads" means any mention: in text, in a directive operand, in a pragma operand;
- **(V4)**, for the count only: each `-D`/`-U` on this command line may be absent or different.

A decision in stable text is **clean** when it is the same in every variant. Rule (2) refuses a judged group that is not clean. All claims below are *soundness* claims against this family: never clean when a variant differs. Over-refusal is allowed and named. Nothing is called exact.

**The operator's decision: how far does V3's "anything" reach?** An arbitrary replacement can run `_Pragma("pop_macro(..)")` on any name.
- **F1 (recommended default):** a hidden stack event matters only for names that have at least one visible stack event in this translation unit, and for `__COUNTER__`.
- **Strict:** it matters for every name. Then two expansions of owned macros in dependency text (an export macro on every class) make every macro defined between them unknown, and every later guard skip is refused.
- F1's residual is exactly `j1`: a dependency whose push *and* pop of a name are both hidden in volatile macros around a stable redefinition (clang 1 / 0). It is pinned by a test and named in the spec. Strict stays available as a Kiln option and a `slip verify` flag.

**A configuration note that matters more than F1.** Generated headers in the build tree (`build/include/**/*.inc`, `.def`) are not a dependency with its own build. They should be declared `--rebuilt`, not read-only. Review i's LLVM setup had them read-only; under V3 every TableGen `.inc` that expands an owned X-macro is a hazard.

## 2. Q1: (A) against (B)

**(A) Slip classifies records.** Review i shows four independent ways it fails, and each needs its own new Kiln record:
- events the dependency's build has and this one lacks (V-1, V-2, SF-1, j2, j3);
- state Slip does not model (guard skips V-4, `#line` V-3, the counter through bindings i06);
- names Slip does not track (i14);
- order rebuilt by sorting locations (`unordered`, `w01`).

Closing them in (A) needs: reads on stack events (3894), `#line` rows (3893b), guard-skip reads, a summary of directives in skipped groups, a record of non-expanded mentions of formerly-defined names, and a sequence number on every row. Slip would then re-implement binding, stack, counter and line state over six record kinds. That is the emulation the operator ruled out, and trigger (c) fires again on the next review.

**(B1) Counterfactual replay** (Kiln re-preprocesses with owned directives absent, and diffs). Rejected. It tests one variant. i03, i04, i14 and k1 to k4 differ only in a variant where a hook macro is defined *otherwise*, which no replay of this build produces. It also doubles preprocessing.

**(B2) Shadow preprocess with divergence bits. Taken.**

Contract (the whole of it, for Slip):
> With `PpOptions::shadow` set, every recorded read (`Read`, owners `Cond`, `Inc`) carries `divergence()`: `None`, `Direct` or `Indirect`. `None` means: in every variant of §1, this read finds the same binding or value. A conditional or inclusion decision all of whose reads are `None` is the same in every variant.

Why it is sound where (A) was not:
- **It is computed where the state changes.** The shadow binding, stack, counter and line state sit next to the real ones in Kiln, updated by the same code path at the same moment. No order is reconstructed. No name is untracked. A new state cell in Kiln gets its shadow in the same change.
- **Absent events are handled by one rule**, havoc: a diverging mention in stable text makes unknown everything a replacement could touch at that point. Kiln knows what that is (it knows `_Pragma` runs in `#if`); Slip does not have to.
- **It has an executable oracle.** Kiln can build the variants itself (empty the volatile files, rebind the hooks at random) and check that every read marked `None` agrees. That differential fuzzer replaces the hand probing of reviews g, h and i. It is part of the request.

Cost on an LLVM-scale unit:
- one flag test per identifier considered for expansion (folded into the "is a macro" test), one map insert per volatile `#define`;
- a shadow entry only for names whose shadow differs: thousands per unit, under 1 MB;
- one bit pair per `Read` (bit 29 is reserved today; one more is needed, or a side table);
- a token scan of a skipped group **only** when its condition diverged (rare by construction).
- Expect well under 1% of preprocessing time. Kiln measures it under its own harness; a budget of 2% on a libc++ unit is the stop line.

Cost in work: one Kiln unit of roughly the size of record stage 3, with a design part. Slip then deletes about 630 lines of `macro_walk.rs` and about 400 lines of stream building in `slip_kiln/src/inclusions.rs`.

One prerequisite on Slip's side: ownership by path must be given to Kiln *before* preprocessing. Today `file_class` is asked lazily after the parse, but it is a pure function of the path and `Declared.files`, both known at job start. If a parse is ever shared between runs with different files, the shadow's classifier becomes part of that parse's identity.

## 3. Q2: the Kiln request (ready to send)

```
KR-180r2: shadow preprocess and divergence bits (supersedes KR-180r)

Why: Slip must know, for each conditional and inclusion decision in a
read-only file, whether it could differ in a build that lacks our owned
files' directives. Slip tried to derive this from records (WP-180,
three reviews, wrong answers each time). The operator's rule: Kiln
answers preprocessor questions. Please cancel WP-3894 and WP-3893b if
not built: this replaces both. WP-3893a (stored pairing) is no longer
needed by us either. WP-3876 is unchanged.

Option: PpOptions::shadow = Some(Shadow {
    volatile: classifier(file) -> bool   // asked once per file entered
    havoc: Stacked | All                 // default Stacked
    params: bool })                      // command-line roots, K4
Requires the full pp record. Off: zero cost, record unchanged.

Variant family (the contract's referent). A variant preprocesses the
same stable (non-volatile) text where
 V1 no directive of a volatile file takes effect;
 V2 every stable instance entered here is entered;
 V3 wherever stable text mentions a name whose binding here differs
    from its binding under V1, the name may be bound to anything;
 V4 (params) each -D/-U may be absent or different.

K1 [P0; DESIGN, then implementation] Shadow state and Read::divergence().
 Contract: divergence() == None  =>  in every variant this read finds
 the same binding/value. Direct: the binding here was made by a
 volatile directive and the shadow is known. Indirect: anything else.
 Reference semantics (yours to refine; the contract above is the test):
  - per name: shadow binding (a DefIx, none, or Unknown) and shadow
    stack (known list, or Unknown), kept only where they differ from
    the real ones;
  - control is "influenced" inside a stable group whose conditional has
    a diverging read (any branch so far) and inside an instance entered
    by a diverging inclusion; it resets to clean at a stable instance
    entered from a volatile file (V2);
  - a volatile directive changes the real state only;
  - a stable directive under clean control changes both; under
    influenced control its target's shadow becomes Unknown;
  - a stable pop with an Unknown shadow stack makes the shadow binding
    Unknown; real and shadow may pop different entries or none, each by
    its own stack;
  - HAVOC: a mention, in stable text or under a stable outermost
    expansion, in text or in any directive or pragma operand, of a name
    whose shadow differs from its real binding (including a name not a
    macro here but one in the shadow, and a function-like macro not
    followed by `(`). Havoc makes Unknown everything a replacement
    could affect at that point in Kiln: with Stacked, the shadow stack
    and binding of every name that has had a stack event, every later
    popped binding, and the counter; with All, also every binding
    changed since the first havoc. A diverging include operand makes
    every shadow binding Unknown (the other file is unknown text).
  - a stack event whose operand diverged is a havoc (the name is
    unknown), not an event of the name it named here.
  - __COUNTER__: diverged for good after a volatile-text expansion, an
    expansion under influenced control, or a havoc.
 Closes Slip review-i V-1 (i01, i01b, i03, i14, i14b, i14c), V-2 (i02,
 i04, i06), and j2, j3, j5.
 [DESIGN: the shadow representation; what a havoc reaches in each
 context (you run _Pragma inside #if operands, as clang does); the
 identifier-table flag that keeps the fast path at one test.]

K2 [P0; implementation] Inclusion decisions are reads.
 reads(ReadOwner::Inc(i)) also holds, for a SkippedGuard row, a Tested
 read of the controlling macro, with divergence(); for SkippedOnce and
 Imported, divergence of the once-state if it can diverge. Closes V-4
 (i08b).

K3 [P0; DESIGN, then implementation] Skipped text of a diverged
 conditional. When a conditional's read diverges, lex its skipped
 groups (your lexer, only then) and apply as "may run in a variant":
 #define/#undef N -> shadow of N Unknown; push_macro/pop_macro with a
 literal operand -> that name's stack (and binding, for pop) Unknown,
 otherwise havoc; #line -> the instance's line state diverged; the
 include family and `import` -> every shadow binding Unknown; a text
 line mentioning any name that is or ever was a macro -> havoc.
 Closes SF-1 (i10), Slip's limit (ii) first half, and under-count L1.
 [DESIGN: which pragmas and directives carry state; nested dead
 conditionals are scanned as flat text.]

K5 [P0; implementation, with K1] Line and builtins. No rows needed.
 A stable #line under influenced control or with a diverging operand
 diverges that instance's line state; a read of __LINE__ after it
 diverges. __INCLUDE_LEVEL__ diverges when a volatile file is on the
 chain. You own the list of builtins whose value is state. Closes V-3
 (i07, i07b).

K4 [P1; implementation] Params. Each -D/-U row is a root. A read also
 carries read_params(owner, k) -> &[root], the command-line roots its
 answer may depend on, by plain taint through the same transfer rules
 (no shadow value needed; over-approximation is fine). Closes SF-2
 (k1 to k4) and under-counts L2, L3.

K6 [P0; with K1] Flags and oracle.
 - SHADOW_INCOMPLETE on the record when a restored prefix, header unit
   or overflow means bits are missing. Slip then treats every read as
   Indirect.
 - A differential fuzzer in your harness: small generated programs
   split into stable and volatile files; run with shadow; build
   variants (volatile directives removed, diverging names rebound at
   random to nothing, a value, a _Pragma push/pop, __COUNTER__, a
   header name); assert every decision whose reads are all None is
   identical. This is the acceptance test for K1 to K5.
 - Dump: -fkiln-dump-pp-record prints `div=direct|indirect` on reads.

Tests we will mirror: every case in Slip's review 180i (sources follow
in this message) and j1 (Stacked: None, the named residual; All:
Indirect), j2, j3, j5.

Order: K1+K5+K6, then K2, K3, then K4. K1 to K3 are needed before any
run with libc++ as a read-only dependency.
```

Case table:

| Review-i case | Closed by | Slip's answer after |
|---|---|---|
| V-1: i01, i01b, i03 | K1 havoc | refused |
| V-1: i14, i14b, i14c | K1 (diverged operand is a havoc) | refused |
| V-2: i02, i04, i06 | K1 counter | refused |
| V-3: i07, i07b | K5 | refused |
| V-4: i08b | K2 | refused |
| SF-1: i10 | K3 | refused |
| SF-2: k1 to k4 | K4 | counted, with roots `PROLOGUE`, `ID`, `S`, `A` |
| N-2: i15, `w01f` control, `a1` | K1 (operand reads judged in Kiln) | not refused |
| N-perf | Slip stops calling `push_of` | gone |

## 4. Q3: the interim (P1b), at the current pin, no Kiln work

It adds four **tripwires** to P1. Each is deliberately coarse, so that it is sound by inspection and holds no model of the stack. All but W1 and W3 are per translation unit, with no position.

- **W1.** A judged condition that reads the builtin `__COUNTER__` or `__LINE__` is a hit. Always. This *replaces* P1's rule (f): the `Counter` events, `counter_chains` and the `Counter` arm are deleted. Closes i02, i04, i06, i07, i07b; keeps i05, i05b, i05c, i17, r02.
- **W2. The stack hazard.** The unit has a hazard when any of these exists anywhere in it:
  - **H1** a stack event in a read-only context that P1's interims (A) or (B) flag, **whatever name it names** (i14, i14b, i14c);
  - **H2** an expansion whose outermost invocation is in a read-only file, in text or in a directive operand, of a definition made in a non-read-only file (i01, i01b, i03, j3, j5);
  - **H3** a read-only, command-line or predefined definition ended (`Undef`, `Replaced`) by a directive in a non-read-only file, or any pop that rule (d′) calls unfaithful; for this the walk tracks every name with a stack event, not only names conditions read (j2);
  - **H4** any conditional in a read-only context, taken or skipped, whose condition or earlier branch is a hit (i10). The walk runs once; if H4 newly sets the hazard, it runs once more.

  Effect: in a unit with a hazard, a judged condition's read of **any name that has a stack event anywhere in the unit** is a hit. Nothing clears it.
  The same, for the count: H2 with a command-line definition is a hazard that carries that root, and such reads are counted with it (k1, k4).
- **W3.** A `SkippedGuard` inclusion in a read-only context of a read-only file is judged as a `Tested` read of its guard macro at the directive, through the same `read_hits`. The guard name comes from Kiln: the `is_guard()` opener of the file's earlier instance and its `reads`. If it cannot be found, it is a hit. Cause and deferral as rule (2). Closes i08b.
- **W4** is H4.

Why this is enough under F1: a shadow binding can differ only through an owned-made definition (H2), an owned directive ending a stable one (H3), an influenced directive (which needs a hit conditional: H4, or a diverging include operand: H2), or a hidden stack event, which under F1 matters only for names with visible stack events. W2 makes all of those names hits.

Cost on LLVM: every wire is gated on something libstdc++ and glibc do not have. No conditional in `/usr/include` or the libstdc++ and libc++ trees here reads `__COUNTER__`, `__LINE__` or `__INCLUDE_LEVEL__` (grep, this container). W2 needs a tracked name with a stack event; review i measured none. Expected: 0 refusals on `lib/Support` and `lib/IR`. The H2 scan of `exps()` runs only when some tracked name has a stack event.

**Named over-refusals of the interim:**
- libc++ as a read-only dependency: `_LIBCPP_PUSH_MACROS` is H1, so every judged read of `min`, `max`, `move`, `erase`, `refresh` is a hit. K1 to K3 must be pinned before such a run (unchanged from 180r).
- i15, `a1`, the `w01f` control: same in both builds, refused.
- h05, h05b to h05f, r07, k2, k3: refused, not counted.
- h08, c3: now refused (W1), were counted.
- r03 and o2 (owned bracket alone) stay not refused only in a unit with no hazard.

**Named residuals of the interim** (pinned by tests, in the spec as limits):
- j1 (F1).
- Limit (ii) as it stands: a skipped group's `#define`/`#undef`, and `import` in a skipped group. H4 covers only its stack effect.
- Counts: L1, L2, L4, L5.

## 5. Q4: P1's fate

**Merge P1 now**, after one claims-only commit on `wp/180r-p1` (no code). It regresses nothing, its mutants are killed, review i confirmed its code against its design, and P1b builds on it. Dropping it would leave h06, h06b, h06d, r01, r02, r04, r05 and r06 accepted on main.

The commit changes exactly this:
1. `spec/verify.md` §2.1 (d′): delete "Pairs nest, so an unfaithful pop inside `(q,p)` is exactly a pair the dependency's build may lack or match differently, which re-matches every pop that encloses it". Write: "An unfaithful pop inside `(q,p)` is a pair the dependency's build may lack or match differently. The rule judges only stack events this build ran; see limit (vi)."
2. §2.1 (f): "is a hit exactly when" becomes "is a hit when"; add "see limit (vi)".
3. New **limit (vi), events only the dependency's build runs** (known wrong answers until P1b): a read-only macro an owned file redefines or an owned macro, expanded in read-only text, that runs a stack event or `__COUNTER__` there (i01, i01b, i02, i03, i04); a push or pop whose operand an owned macro chose and that names an untracked macro here (i14, i14b, i14c); `__COUNTER__` through a binding an unfaithful pop restored (i06); `#line` (i07, i07b); a guard skip after an unfaithful pop (i08b).
4. Limit (ii): "a skipped group defines a macro" becomes "a skipped group holds a `#define`, `#undef`, `push_macro`, `pop_macro` or `#line`" (i10).
5. The count's contract: delete "and exact outside these named classes". Write: "the count is informational and per observer; it is a lower bound, and the classes below are the known ways it is off." Add **L6**: a `-D` macro whose replacement in the dependency's build would run a stack event or `__COUNTER__`, or name another macro in a pragma operand (k1 to k4). L3 gains "also a rule (2) limit, (vi)".
6. §9.2 (b) mirrors 1 to 5. `spec/landed/verify/WP-180.md` §14: replace each "exact" with the sentence of item 5, and add "review i: FIX; design 180r2".
7. The module comment of `macro_walk.rs`: "is a hit iff" becomes "is a hit when" for `__COUNTER__`. (A comment; the only non-spec line.)

## 6. Q6: packages

| # | What | Who | Depends on |
|---|---|---|---|
| C0 | Claims-only commit (§5), then merge P1 | coordinator | none |
| KR | Send KR-180r2 (§3) with the i and j sources | coordinator, today | none |
| P1b | Tripwires (§4), tests (§7), spec | Opus implementer here, independent Opus review (trusted base, rule (b)) | C0 |
| K | K1+K5+K6, K2, K3, then K4 | kiln-helper (its Fable for the DESIGN parts) | Kiln thaw, Thu 12-03 |
| P3 | Slip on the shadow | neon, independent Opus review | pin holds K1 to K3 |
| P4 | Counts on params | neon | pin holds K4 |

**P1b deliverables.** `slip_kiln`: hazard facts H1 to H3 and guard names from records; drop `Counter` events. `macro_walk.rs`: W1, W2, W3; delete the `Counter` arm. Spec: (f) becomes W1; limit (vi) becomes "closed by tripwires" with the §4 over-refusals and residuals; the variant family of §1 goes in as the definition of "the dependency's build". Ledger row 47 gains the tripwires, removal by P3.

P1b stop conditions (report, do not patch):
- any new refusal on LLVM `lib/Support` or `lib/IR`; report the site;
- a wire needs stack depth, contents, or a position for the hazard;
- W3 cannot get the guard name from Kiln's rows for an ordinary `#ifndef` guard;
- the H2 scan costs more than 3% of digest time on the 30-header libc++ unit;
- a review finds a wrong answer inside F1: back to Fable, and P1b's wires become "any stack event in the unit refuses every judged group".

**P3 deliverables.**
1. `slip_kiln` passes the path classifier to Kiln before preprocessing (`ParseOptions`), and forwards `divergence()`.
2. Rule (2) becomes: a judged group is a hit when a read of its condition or of an earlier branch diverges; with the own-file exemption, a `Direct` read of a definition made in the group's own file is ignored. A judged skipped inclusion is a hit when a read of `Inc(i)` diverges. `SHADOW_INCOMPLETE` makes every judged group a hit.
3. **Deleted:** `crates/slip_digest/src/macro_walk.rs`, whole. In `crates/slip_kiln/src/inclusions.rs`: `PpStream`, `PpEventKind`, `StackVia`, `build_stream`, `Tracked`, `counter_chains`, `place_stream_items`, `Slots::child`, `operand_macro`, `StackMark`/`DirExp`, the `unordered` flag. Ledger row 47. Interims (A), (B), W1 to W4. Every use of `push_of`.
4. **Kept in Slip** (ownership, not preprocessing): which groups are judged (read-only context, tainted files, the `can_refuse` narrowing), the own-file exemption, deferral and `ownership_pending`, section 47.
5. Spec: rule (2) (a) to (f) collapse to the variant family plus "Kiln's divergence"; limits (ii) first half, (vi), L1 go; `--pp-variants=strict` documented.

P3 stop conditions: any Slip code that decides what a directive did; any i, j, g, h or r case whose answer needs a Slip-side rule (it becomes a Kiln defect with its repro).

## 7. Q5: tests and mutants

All permanent, non-`zz`, in `crates/slip_digest/tests/rules.rs`, each with its clang result in a comment and its P3 expectation where that differs. The i and k sources are `refs/archive/review-180i`; j sources are in `cxx/`.

| Test | Cases | P1b expectation |
|---|---|---|
| `wp180r2_hidden_stack_event_in_ro_text_refused` | i01, i01b, i03, j3, j5 | refused (H2) |
| `wp180r2_owned_undef_of_ro_macro_mentioned_in_ro_text_refused` | j2 | refused (H3) |
| `wp180r2_stack_operand_names_untracked_macro_refused` | i14, i14b, i14c | refused (H1) |
| `wp180r2_counter_and_line_reads_refused` | i02, i04, i05, i05b, i05c, i06, i07, i07b, i17 | refused (W1) |
| `wp180r2_guard_skip_after_unfaithful_pop_refused` | i08, i08b; control: a clean guard skip is not refused | refused (W3) |
| `wp180r2_nested_pushes_across_files_refused` | i09 | refused |
| `wp180r2_skipped_group_holds_push_refused` | i10; control: the same group with no stack event in the unit is not refused | refused (H4) |
| `wp180r2_interim_over_refusals` | i15, k2, k3 | refused; comments give P3: i15 not refused, k2 counted `[ID]`, k3 counted `[S]` |
| `wp180r2_ms_pragma_fails_closed` | i16 | parse fails, unit indeterminate |
| `wp180r2_count_hidden_event_from_cmdline_macro` | k1, k4 | counted `[PROLOGUE]`, `[A]` |
| `wp180r2_f1_residual_hidden_pair` | j1 | **not refused** (named residual); comment: strict refuses |
| `wp180r2_owned_bracket_without_hazard_not_refused` | r03, o2 | not refused |

Existing P1 tests whose expectation changes in P1b: `c3` and `h08` become refused (W1). List each in the handback; anything else that flips is a stop.

P1b mutants, each killed by a named test:
- T1 W1 ignores `__LINE__`;
- T2 H1 only for tracked names (reopens i14);
- T3 H2 skips directive operands (reopens j3, j5);
- T4 H2 skips nested expansions (reopens k4 and an i03 variant inside a read-only wrapper macro);
- T5 H3 off;
- T6 H4 only for skipped groups with an inclusion (reopens i10);
- T7 the hazard taints only names read before it (position-dependent);
- T8 W3 off;
- T9 W3 applies to owned files (must flip a tainted-file fixture);
- T10 the hazard cleared by a clean `#define`.
P1's M1 to M8 and M10 stay killed; M9 goes with rule (f).

Kiln's acceptance is the K6 fuzzer plus goldens for each i, j, k case. P3 mutants in Slip: earlier-branch reads ignored; `Indirect` treated as exempt; `Inc` reads ignored; `SHADOW_INCOMPLETE` ignored; the classifier answers "stable" for rebuilt files.

## 8. For the operator, in three lines

- The preprocessor question moves into Kiln as one feature with a fuzzer for an oracle. Slip's emulation (`macro_walk.rs`) is deleted when it lands.
- Until then: P1 merges with honest claims, and a coarse fail-closed package closes every review-i case at no cost on LLVM. libc++ as a read-only dependency stays over-refused until Kiln lands K1 to K3.
- Please decide F1 or strict (§1), and confirm that generated build-tree headers are declared `--rebuilt`.
