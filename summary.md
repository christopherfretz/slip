The design is written: `/Volumes/AgentWork/slip-helper/.build/design-227r/design.md` (322 lines). The verdict is **(A): close PR #81 unmerged, drop package 1, and extract `lookup_holds` directly from Kiln's routes**.

All seven review repros, dumped with Kiln main `0b7742338`, already carry the route the head's code failed to derive, and clang 19 confirms each pre, wrong and design image. The fold side (kind 7, `S4Adl`) is already on Slip's main, so what remains is one extract package, not two.

## Decisions

- **Q2, the rules.** Slip reads four Kiln tables (entries, per-specialisation rows, substitution rows, token-less selections) and runs no lookup of its own.
  - **Found unit:** the declaration lookup returned; for a using-shadow, its using-declaration. The target is never consulted.
  - **Holder:** the entry's holder; for a per-specialisation row, the pattern entry's; for a token-less row, the `holder` field WP-3957 adds.
  - **Holds come from selections only.** Definition-context found sets give no hold, which is what removes the 41 over-tied pins.
  - **One place reads the migration rule:** a found declaration outside the root is always alive only if its scope still encloses the holder after the move (Amendment A3 made exact, proved three ways).
  - **Six fail-closed rules** give `lookup_unknown`.
- **Narrowing of F1 §3.1.** A named call found at the entity's own keyed declaration stays with the requalifier rules, dependent or not. Holding every per-specialisation row would tie each template to its callees (712 such rows in 6 TUs).
- **Deletions.** `adl_partners`, `inline_root`, `enclosing_namespace`, `AdlMiss`, `adl_using_ties`, `tie_with_using` and WJ2's ADL block go; none of PR #81's helpers land. Its `adl_hold_*` fixtures carry over as tests.
- **Q3, the classes.** TL (token-less selection untied, WA-1), VIA (found through a using-declaration, WA-2), UDIR (ordinary lookup through a using-directive, WA-3), PERINST (hold from the found set, not the selection, SR). Each has the review's repros plus my variants.
- **Q4, the pin (revised for the operator's ruling).** The pin move is WP-233, not a package of this design.
  - **P1 does not wait for WP-3957.** Only P2 does (token-less rows found by ordinary lookup), and with it the LLVM reading of record.
  - WP-3886 part D is not needed; part E is for the arrivals package.
  - The proofs were made at `0b7742338`, an ancestor of `7445c40de`; I did not re-run them at the newer commit.
- **Q5, packages.**
  - **P1:** the extract, by neon on WP-233's branch, with an independent Opus review. It has 14 named mutants and a fact-level golden per fixture.
  - **P2:** token-less ordinary routes.
  - **P3:** the coordinator's lib/Support then lib/IR measure, with stop conditions.
  - **P4:** arrivals.
  - **P5:** optional precision.
  - **Cap:** two fix rounds on P1; a third FIX, a wrong answer in a named class, or lookup logic "fixed" rather than deleted returns it to Fable.
- **Q6, spec and ledger.** Replacement text for `spec/migrate.md` is in §6. Ledger rows 42 and 45 are deleted at P1. Row 44 is the unrelated mangled-names row and is not touched.

## Findings beyond the brief

- **K-D1, a Kiln defect on main.** A per-specialisation row of a call in a function body can lack `how`, the ADL set and routes when the callee has two overloads. Slip cannot fail closed on it. It occurs in LLVM at `ADL.h:29` and `:37`; the repro is `cxx/kd1_body_row_no_routes.cpp`.
- **Duplicate using-directives give `routes=incomplete`.** Ten rows in lib/Support (`Unix/Process.inc:63`, `Unix/Signals.inc:529`, `Unix/Program.inc:233`) would fail three TUs' extracts. The repro is `cxx/v15_dup_directive.cpp`.
- **Arrivals are still open.** After P1–P3, "no known wrong answer" means no known wrong retention; an arrival is caught by verify, not planned.
- **A non-call class to probe in P1** (`cxx/v13`): a type or a function named without a call, found through a using-declaration whose target is outside the root. It belongs to the requalifier, not to holds.

## What goes to kiln-helper now (§7)

1. WP-3957: confirm holder semantics, with a repro.
2. K-D1, critical.
3. A stated contract for when a route set is present, or a three-valued read.
4. Complete routes for (a) several directives reaching the same declaration, critical, and (b) directive chains.
5. Routes for unqualified non-call function names, low priority.
6. WP-3886: drop part D, do part E next.
7. For information: Slip follows Kiln main.

## Housekeeping

- The Kiln worktree `slip/.worktrees/design-227r-kiln` and `/build/slip-helper/target-design-227r-kiln` are removed, and nothing of mine is still running.
- `slip/kiln` in the main Slip checkout is at `60fb5ab9d`, while Slip's tree records `fd3b10ed0`. I did not move it.

Proofs are in `/Volumes/AgentWork/slip-helper/.build/design-227r/cxx/` (`RESULTS.txt` lists every clang result) and the LLVM route census is in `/Volumes/AgentWork/slip-helper/.build/design-227r/census/`.