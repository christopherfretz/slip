# Fable design revisit 227r: F1-ADL package 1 (WP-227) after a review found wrong answers in lookup-emulating code (model: fable; designer; 2026-12-01)

Your answer is taken as the design. Write it to `/Volumes/AgentWork/slip-helper/.build/design-227r/design.md`, and put clang 19 proofs under `.build/design-227r/cxx/`.

## Why you are called
**Operator rule, revisit trigger (c).** A wrong answer in Slip code that emulates C++ semantics Kiln implements (lookup, overload/ADL) means: ask Kiln for the query, then a design revisit on top of it, before any fix round. The rule also says Kiln is mutable and Slip builds no fix-up infrastructure: a missing or wrong Kiln record is fixed at Kiln. And there is no second reader.

**WP-227** (package 1 of the F1-ADL design, the interim use-driven tie) is PR #81, neon's head `0252d16d8`. Its independent review is **FIX**:
- **WA-1**: implicit uses that only Kiln's token-less rows record (§18.15; defaulted `==`, range-for `!=`) are untied. This is a regression from main. Slip never reads `token_less_selections()`.
- **WA-2**: a named ordinary call through a using-declaration whose target is outside the root (class holder, specialisation row, function holder).
- **WA-3**: unqualified lookup through a using-directive. I-b ignores the row's route; `ns_encloses_for_unqual` follows only enclosing namespaces.
- **SR**: on LLVM lib/Support there are 545 stayers against about 480, with 41 pins over-tied. Pass 2 ties a holder whose dependent definition-context found set holds the shadow, even when the instantiation picks a built-in.
- **FU**: `origin()`, `ns_encloses_for_unqual`, `inline_root`, `adl_bringers_of` and `is_implicit_adl_name` re-derive Kiln's job. I-c duplicates rows Kiln already records.

## Read
- The design: `slip/docs/design/notes/f1-adl-lookup-holds.md` on main. Read all of it, including Kiln's answer and Amendment A3. Its §6 is the interim (package 1) and §7 the packages.
- `slip/docs/wp/WP-227.md` (on PR #81's branch `origin/wp/227-*`; find it with `git branch -r | grep 227`).
- The review: `/Volumes/AgentWork/slip-helper/.build/review-227/findings.md`. Its probes are on `origin/review-probes/227` (`6ce87d6df`: `zz_review227.rs`, `zz_review227_llvm.rs`).
- Neon's handback: `.build/review-227/neon-handback.md`.
- Kiln at the pin: `slip/kiln/` (49015a109), spec §18.13–§18.15. Kiln main has more: **WP-3885 (Kiln PR #1038, routes A–C) has landed on Kiln main past our pin.** Read it from a Kiln checkout at `origin/main`. Use a worktree under `/Volumes/AgentWork/slip-helper/slip/.worktrees/`; do not move the pin of any existing checkout.
- **Kiln's answers to Q1–Q4** (below; appended when they arrive).

## Questions
1. **Fix package 1, or drop it?** Now that WP-3885 is on Kiln main, is the right move:
   - (A) to drop package 1 (close PR #81 unmerged) and go straight to package 4, extracting `lookup_holds` from Kiln's routes, at a Kiln pin that holds 3885; or
   - (B) to fix package 1; or
   - something else?

   Weigh correctness first, then how soon the operator's migration runs on LLVM with no known wrong answer, then quota. Neon implements; our seats review.
2. **The design on Kiln's records.** Give the rules by which Slip decides a hold from Kiln rows alone:
   - holder;
   - selected entity;
   - route (found where, through which using-declaration or using-directive, by ADL, ordinary lookup or both);
   - per-instantiation selection;
   - token-less (implicit) rows.

   Slip keeps no lookup logic of its own. For every Slip function the review lists as FU, say whether it is deleted and what replaces it.
3. **The three WA classes and the SR.** Show how each closes under your design. Use the review's repros (R-1, R-3, R-8, R-9, R-16, R-17, R-20) and your own variants, each with clang 19 pre/post results. Name the bug class for each, so the implementer and reviewer can run variants.
4. **The pin.** Which Kiln WPs must the pin hold (3885 at least; 3886 for D–E?). Is a pin move to Kiln main safe now (release 1.4.0 is RC#3 at 49015a109)? What does Slip need from kiln-helper (requests, with repros) that 3885 does not give?
5. **Packages.** Who does what, in what order, with tests (permanent, non-`zz`; every review repro becomes one), mutants, stop conditions, and the LLVM lib/Support and lib/IR measures (stay set, pins, verified/mismatch, wall time, RSS). Include the cap: how many fix rounds before the next revisit.
6. **Spec text** for `spec/migrate.md` and the ledger (rows 42, 44, 45; current numbering on main `180f623d0`), as replacement text.

## Output
`design.md` with:
- §0, a verdict and the decision of Q1;
- one section per question;
- a "What goes to kiln-helper now" list, with each item as a self-contained request including its repro.

Keep it under about 400 lines. clang 19 is on the host (`clang++-19`). Write only under `.build/design-227r/` and your own worktree. Remove the worktree at the end.

## Kiln's answers (kiln-helper, 2026-12-01)
Received 17:24. "Main" is Kiln origin/main `0b7742338` (holds WP-3885, #1038); "pin" is 49015a109. Probes: `/tmp/claude-0/-Volumes-AgentWork-kiln-helper/fe74fc5e-58c4-4ac0-a30e-158a90c976bc/scratchpad/slipq/` (q1..q4). These are read-only for you. If they are not readable, rebuild them from the text below. Dump with `-fsyntax-only -fkiln-dump-written-refs`.

- **Q1, holder on token-less rows: NO, on main and at the pin.** `TokenLessSelection` has a `cause` but no holder field:
  - Decl(defaulted fn) for DefaultedCmpMember;
  - Stmt(CXXForRangeStmt) for range-for;
  - Decl(DecompositionDecl) for `get`/`tuple_size`.

  There is also a bug on main: every DefaultedCmpMember row reached through ordinary lookup prints `routes=incomplete`, even in a non-template class (`written_refs_tokenless.rs:373` takes the template-definition path). Range-for rows of the same shape are complete.

  Both go into **Kiln WP-3957**, which started 12-01 17:24 on Opus, ETA half a day to a day. It adds a `holder` field (§18.3 rule, dumped `in=`, carried in PCH/BMI) and makes DefaultedCmpMember routes complete.
- **Q2, the route through `using namespace a`: YES on main (WP-3885 Route).** The row is:

  `'|' -> ext::ops::operator|@2:31 found=legacy::a::operator|@3:65 in=legacy::b::H::v udir=legacy::a@4:17 ... routes=ord(legacy@3:11,udir=legacy::a@4:17->legacy::a::operator|@3:65)`

  - The scope is the nearest namespace enclosing both b and a ([namespace.udir]/2).
  - Dependent forms (class and function templates) carry the same route on per-specialisation rows.
  - It fails closed (`routes=incomplete`) on transitive directive chains of 2 or more hops and on more than one directive path (§18.16.4).
  - The pin has only `found=` (the shadow) and `udir=`: no route list, no completeness flag.
- **Q3, per-instantiation selection: YES on main and at the pin (§18.13.6).** There is one row per recorded specialisation, keyed by `written_spec_key()`:
  - built-in: `'&' -> (builtin) spec=user::f<int> how=builtin routes=none`;
  - user operator: `'&' -> N::operator& found=user::operator& spec=user::f<N::S> how=both routes=ord(...),adl-ns(...)`.

  So a shadow can be tied only to the specialisations that chose it. Today's Pass 2 over-tie reads the definition-context found set instead.
- **Q4, a named call through a using-declaration: YES on main and at the pin** (the pin has no `routes=`).
  - Row: `'combine' -> ext::combine found=legacy::combine in=legacy::H::v routes=ord(legacy@4:11->legacy::combine@4:33)`.
  - A template target gives `-> ext::tcombine<double> found=legacy::tcombine`.
  - The global `combine` is correctly not picked.
  - The holder is the field `legacy::H::v` (§18.3), with context H.

kiln-helper found no other wrong answers in its probes. It says the redesign can build on Q2–Q4 now and on WP-3957 for Q1, and it will say when 3957 lands.
