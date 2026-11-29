I found no false verify in WP-197: no mover verifies without moving, and no moved entity's binding change goes unreported. I recommend merging it as trusted base once it is stacked on WP-175's final round and the two must-fix items below are done (a false claim in the spec, and two untested refusals).

Every wrong answer I found fails closed. Two are correct stayers reported as findings; both come from the existing facts (WP-175) or from `slip verify` (WP-144), not from the writer. Several more refusal classes look common in LLVM. They don't affect correctness, but they decide whether the writer can be used on the migration at all: as things stand it will refuse most real LLVM bases.

## Wrong answers (all fail closed; none excuses a mover or hides a binding change)

Every tree was checked with `clang++-19 -std=c++20 -fsyntax-only`; the multi-TU pinned class was also linked. The probes are in `/Volumes/AgentWork/slip-helper/.build/review-197/zz_r197.rs`. To re-run one, copy it to `crates/slip_cli/tests/` and run `cargo test -p slip_cli --test zz_r197 <name> -- --nocapture`. Raw output is in `zz{1..5}.blocks` in the same directory.

**W1. A using-declaration in the target namespace makes a correct stayer a finding.** This is a gap in kind 5's facts and predates this unit: I disabled `keyed_in_namespace` and the shadows are still not listed.
- Tree: `dep/o.h` holds `namespace other { struct O { int o; }; }`. `a.cpp` (owned, unchanged) holds `namespace acme { using other::O; } int ua(){return sizeof(acme::O);}`. `mv.cpp` moves `legacy::Mv` to `acme`.
- Lines written: `relocate legacy => :: acme`, `existing acme::O` (as `existing_local` for `a.cpp`). They do not read back.
- Verify: `a.cpp: Mismatch [Removed acme::<shadow other::O>] [Added legacy (the moved part of acme)] [Added acme::<shadow other::O>]`.
- What fixes it: with both `existing acme::<using other::O>` and `existing acme::<shadow other::O>`, the run verifies (probe `zz_r3_using_shadow_texts`). Kind 5 lists the using-declaration but never its shadows.
- The compatibility shape `namespace acme { using legacy::st; }` fails the same way (probe `zz_r2_q3_using_decl_of_legacy_mover_in_target`).
- How common: llvm/include has 24 using-declarations at column 0 in 11 headers. They include `ADT/ADL.h` (`using std::begin;` and five more), which nearly every TU reaches through `STLExtras.h`. For a target root shaped like that, every observer fails.
- Fix: kind 5 (`crates/slip_refactor/src/relocate/existing.rs:83` area) also lists each using-shadow, with the same program-wide or local rule; then add a test that verifies.

**W2. `extern "C"` inside the target namespace in owned code makes a correct stayer a finding.**
- Tree: `a.cpp` holds `namespace acme { extern "C" int acme_c(int); } int ua(){return acme::acme_c(1);}`, plus the `Mv` mover.
- Lines: only `relocate`. No line can help: `slip declare` refuses C-linkage entities in `existing`.
- Verify: `a.cpp: Mismatch [Removed acme] [Added acme]`; with a class beside it, `[Added legacy (the moved part of acme)]`.
- This is on the verify side (WP-144's namespace views). It is rare in LLVM.

## Must-fix
1. **The text can resolve to another entity**, contrary to `spec/migrate.md:778`, `spec/landed/verify/WP-197.md` §3 and `docs/wp/WP-197.md:292`.
   - Tree: `a.cpp` holds `namespace legacy { template<class T> int tf(T){return 0;} struct Mv{}; }` with `stay legacy::tf`. `b.cpp` includes `dep/d.h`, which holds `namespace legacy { namespace tf { struct Z{}; } }`.
   - Line: `kept legacy::tf`. It reads back to `kept: [ab7a7f97…]` (the dependency's namespace) instead of the writer's `5ca65fb2…`.
   - `by_text` only sees fact names, and namespaces are not in the facts.
   - Today the result fails closed (the template is then not kept, so `direct 1`), but the claim is false and nothing enforces a read-back.
   - Fix: correct the three texts. Make `text` reachable only through a checked API (or private), and in the M4-C1 brief require every consumer to read the text back and compare. Longer term, see should-fix 3.
2. **Two refusal branches have no non-`zz` test** (mutants r8 and r7 survived):
   - The local-resident half of the collision check (`declare_writer.rs:681-682`) is the local half of the package's named mutation "a resident and a colliding mover both accepted".
   - `resident_in_two_classes` (`declare_writer.rs:647`): the r2-q3k shape (`-DLOCAL` makes `acme::pl` static in one observer) is only refused in my `zz` probe.
   - Add one test each.

## Should-fix
1. **A kept class template with a hidden friend makes the writer refuse.**
   - Tree: `namespace legacy { template<class T> struct FT { friend int gg(FT){return 3;} }; struct Mv{}; }` with `stay legacy::FT`, whether or not `gg` is instantiated.
   - Result: `no_name` for an `S7Primary` key that kind 1 does not name. The fold puts keys with no entity info into `kept` (`fold.rs:977`).
   - This is WP-175's to fix. It is common: ADT alone has 21 or more hidden-friend definitions across 10 headers.
2. **After FR7, `extern "C"` hits the same refusal.** Details are under Q5 below; the fix is to leave C-linkage keys out of `kept`, since verify never counts them.
3. **Names: use the records' §6.1 names, not `display_name`.** Today's names cause three things:
   - Text that does not read back: function templates, kept entities whose signature names a mover, inline namespaces (`existing acme::X` for `acme::v1::X`), and residents in owned headers that are also reached through read-only ones.
   - `ambiguous_name` refusals that the records' names would not produce: an overload set of function templates with one stayer (common in LLVM), and an inline-namespace entity next to a same-text one (`legacy::v1::k(int)` beside a dependency's `legacy::k(int)`). Under libc++'s `std::__1`, every line is affected.
   - Location: `declare_writer.rs:695-734`.
4. **`declared_as` returns `None` for things the `relocate` line does relocate**: nested namespaces under `from`, and using-declarations under `from`, which kind 1 does not list.
   - The handback's claim that a using-declaration gives `Relocated` was never tested: the variant test only iterates `names.entities`, and those hold the alias, not the using-declaration.
   - Fix the contract text (`spec/migrate.md:799`) or answer those cases.
5. **`DeclaredLines.declared`, `.text` and `.files` are `pub` and mutable** (`declare_writer.rs:316-321`), so `declared_as` can fall out of step with them. Make them private with getters.
6. **Survivors r5 and r3 need tests**: a resident in an inline namespace (verifies today), and a resident that is program-wide in one observer and local in another.
7. **`Collisions::Checked(&[])` can be built by any caller with no proof.** Today the writer refuses every basis that has both residents and movers until WP-196 lands, which is the normal case if owned code already uses the new root. Have the fold produce that value when S5 lands.

## Notes
- If a caller lies with `Checked(&[])`, verify still catches the collision. I tested a class and a function (`b.cpp: Mismatch [Removed legacy::W] … [Added acme::W]`), so S5's refusal is belt and braces.
- On the merge with FR7: kind 1 gains `is_unit`, so "Kind 1's payload is unchanged" becomes stale. `entity_names` will read non-unit entries into `by_text`, which means more ambiguity refusals but nothing unsafe.
- The fold keeps the smaller of two resident names, while `entity_names` fails closed on two names. A resident named two ways across observers therefore gets through the fold and is refused by the writer.

## Q1–Q8

**Q1 (`kept`).** Every shape verified with the lines written, and each went stale without `kept`.
- An S1 function owned in one observer only: `kept legacy::df(int)`.
- Seen only by inclusion in one TU and owned in another, as a class, a function and a static in a header.
- Reached only by inclusion in every observer (`lone`, `LS`): `direct 2` without kept.
- A stayer whose only use is in a template instantiated in one TU: `kept legacy::C` (S2).
- An S7 template with its partial and explicit specialisations across TUs: three kept lines.
- A pinned class with out-of-line members in `p.cpp` (links).
- By inclusion in one TU and a true dependency in another (`X2`): kept, and `a.cpp direct 1` without it.

Nothing a mover owns can get into `kept`, by construction. "Raw key" is the right test for `kept_beside_mover`: a static of one key in two files with only one pinned is refused, and so is an S2 program-wide key beside a local mover of the same key. That matches verify's own stated limit in §9.2.

**Q2 (kind 7).**
- `only_by_inclusion` is `Walk::only_by_inclusion` (`owned.rs:868`), the same one verify uses (`rule_use.rs:279`), so there is no second implementation. The member filter on top of it is local, and the deduction-guide check goes through `deduction_guide_template`, a different helper with the same condition.
- The OR is right when observers disagree: `kept` never hurts an observer where the entity is a dependency.
- An old blob without kind 7 reads as "never only by inclusion". That only makes `kept` smaller, so it fails closed (stale) and cannot excuse a mover.
- `FACT_BLOB_FORMAT` 1 is still right: old readers ignore kind 7, which also fails closed.
- The fallback-key entries cannot be flagged, so the entity is left out of `kept` and counted `direct`: fails closed, as the implementer said.

**Q3 (residents).** Nothing was listed in the wrong class:
- a static in a header included by two TUs: local @`h.h`;
- a static declared in a header and defined in two `.cpp` files: three local entries, verified;
- an unnamed namespace in a header: local;
- `inline`, `const` and `constexpr` variables: correct classes;
- a header included by an owned file and a read-only file: verified;
- linkage that depends on the configuration: refused.

`keyed_in_namespace` drops nothing that verify needs. Inline-namespace members, both hidden-friend forms and friends defined out of class are listed and verify. Enumerators are dropped and follow their enum. The using-declaration failure (W1) is not caused by this filter. Collisions are answered under Notes.

**Q4 (names).**
- Overloads, two different kinds with the same text across TUs, and the same name in two unnamed namespaces are all handled correctly.
- The text can resolve to the wrong entity (must-fix 1).
- No consumer of the text exists yet. The spec's "a consumer reads it back" is not enforced anywhere.

**Q5 (`extern "C"` on FR7 `a8fa76f88`, scratch copy, since removed).**
- The fold no longer refuses. A declared-only function, one reached through a read-only include, and the braced form each fold to `S2DeclaredOnly` and land in `kept`, with no kind 1 entry naming them. A defined one moves.
- So after the merge the writer refuses with `no_name` (fails closed). Verify never counts C-linkage entities, so the fold should leave them out of `kept`. The pinned test `variant_extern_c_declared_only_fold_refuses` will need updating.

**Q6 (`declared_as`).**
- An alias gives `Relocated`.
- A redeclaration in another file has the same key and gives `Relocated`.
- A using-declaration under `from` and nested namespaces give `None` (should-fix 4).

**Q7 (mutants).** All 13 of the implementer's mutants are still killed. Of my 8:

| Mutant | Killed by |
|---|---|
| r1: kind 7 never written for local entries | `relocate_fold::kept_only_by_inclusion_variants` |
| r2: `ever_owned` taken from the first observer only | `declared_writer::kept_dependency_in_other_observer`, `relocate_fold::fold_ownership_two_observers` |
| r3: resident class decided by the first seen | **survived** |
| r4: names compared by kind only | `declare_writer::names_two_names_for_one_key_fail_closed` |
| r5: `keyed_in_namespace` drops inline namespaces | **survived** |
| r6: `kept_beside_mover` ignores local movers | `local_kept_beside_local_mover_refused`, `writer_refuses_local_kept_beside_mover_case5` |
| r7: two-classes check removed | **survived** |
| r8: collision check ignores local residents | **survived** |

**Q8 (regressions).** All green, run one at a time: `slip_reduce --lib` 6, `--test fold` 41, `relocate_fold` 39 (1 ignored), `relocate_render` 41, `slip_model --test migrate` 7, `declare` 46, `declared_writer` 19, `pitfalls` 21. `slip_verify --lib` has 0 unit tests. The `counterfactual_oracle` flake did not come up.

## Kiln findings
None.

The probe outputs, mutant logs and regression logs are all in `/Volumes/AgentWork/slip-helper/.build/review-197/`. The worktree's `git status --short` is empty, and the test root and scratch copy are removed.