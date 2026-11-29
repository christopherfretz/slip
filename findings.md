**Verdict: merge as trusted base.** I found no wrong answer: no pair where the digest says `equal` while clang gives the sides different meanings. Three should-fixes follow. None of them blocks the merge, and each can go in a follow-up.

## Wrong answers
None. I wrote 47 probes. Both sides of every pair pass `clang++-19 -std=c++20 -fsyntax-only`, and I ran the pairs whose lookup differs. 31 are expected equal and are equal. 16 are expected to differ and do.

## Must-fix
None.

## Should-fix
1. **The "anchor not found" path defaults to a view, and no shipped test reaches it.**
   - **Where:** `decl_scope.rs:414` calls `w.write_ref(&mut one, scope)` when `key_namespace_view` returns `None` (`keys.rs:911`). That writes the namespace's own view, which `verify.md:759` ("never in the namespace's own view") rules out.
   - **How to reach it:** a C-linkage function declared in a nested namespace and defined with a qualifier in an outer opening.
     - Probe `q2h`: `namespace legacy { namespace d { extern "C" int cfun(); } int d::cfun() { return 1; } }`, against the same code under `acme`. `existing.txt` is `acme::x()`.
     - **Result:** `legacy::d::cfun()` changed. This fails closed: it over-refuses and is not a wrong answer.
     - **Control `q2h2`:** `extern "C"` defined inside `d` is equal.
   - **Test gap:** my mutant N5 (on `None`, write the mapped view) passes the whole shipped suite. Only `q2h` kills it.
   - **Fix:** either use §3.4's C-linkage membership view (mapped iff the declaration is in an owned file and the namespace is not listed whole), or state the fallback in the spec. Either way, ship `q2h` as a fixture.
2. **The fixture `out-of-line-opening-to-file-scope` does not show what it claims.**
   - Its comment (`expect.txt:1`) says the move changes unqualified lookup. I ran both sides, and both return 20 (`legacy::helper` / `acme::helper`).
   - An out-of-line body looks names up through the class's namespace chain, wherever the definition is written. So only the `lexical_ctx` row differs in that pair, and WP-209 deliverable 2 ("where the body's unqualified lookup changes") is not met.
   - **Fix:** ship my pairs `q1e`, `q1f`, `q1g` and `q1h` as differ fixtures. Their lookup really changes (the run results are under Q1), and the digest catches each one through the body's references.
3. **Neon's audit misses one way to reach the non-R1 `expr_nns` site.**
   - `templ.rs:486` → `types.rs:717` (`None => self.write_ref(s, ns)`) is reached by `CXXDependentScopeMemberExpr` (Kiln `templates.rs:2404`, `dependent_member`) for `t.N::g()` with `N` a namespace.
   - clang-19 accepts this in a template that is never instantiated. Instantiating it is an error ("'N::g' is not a member of class 'D'"), so no instance of it has a meaning.
   - So it is not a wrong answer and only affects ill-formed code. But the claim that "the code cannot reach `Nns::Namespace` with `found == None`" is false. Correct the audit record.

## Notes
- **`probe == 0` guard (`decl_scope.rs:408`, `ns_refs.rs:391`).** It cannot be reached:
  - in probe writing, `lexical()` never runs for a scope written as a namespace;
  - probes only write keys; content hashes cover only content-kind declarations, whose lexical scope equals their semantic one;
  - numbering mode only streams local declarations, written inside functions.

  Mutant N4 survives, as an equivalent. The probe-writing list (a) in `digest.md:1247` should name `write_ns_in_view`.
- **`probe_causes` merge (`keys.rs:901`).** It is equivalent (mutant N3 survives). The anchor's own key, through `key_in`'s `view_cause`, already carries the same cause into the unit's key chain.
- **Spec wording.** "to another opening" (`digest.md` ~1106, `verify.md:765`) should say "another namespace's opening". Another opening of the same namespace is equal (`q1a`).
- **Over-refusals already on main, not this unit's.**
  - A class-only relocation (`relocate legacy::C => acme :: C`) differs for every member defined out of line in its namespace's opening (`q1i`). No namespace rule is involved, so this is the old code path.
  - A deeper target (`=> acme :: v2`) with the definition in the outer `acme` opening also differs (`q1k`).
- **Extra derived differences.** In differ cases with a staying namespace (`q1c3`, `q1g`, `q1d4`), the derived `legacy::y()` also differs. It is a derived difference only, and the controls `c1` and `c2` are equal.

## Q1: can the member's view hide a real change?
No.
- **Why it cannot:** a definition written outside its class must be in a namespace that encloses the class. Writing that namespace in the member's view (C's mapped key, or the plain name) maps it one-to-one onto the pre image's namespace. A lexical move changes body lookup only through the point of declaration, and the body's references catch that.
- **Differ as expected:**
  - from inside an opening to file scope, and the reverse (`q1b`);
  - between the outer opening and an inline namespace, with the class moved (`q1c`) and existing (`q1c3`);
  - from an outer opening to a nested opening that holds an existing entity (`q1d2`);
  - into `acme::d` listed whole (`q1d4`);
  - through macros and `#include` (`q5d`, `q5e`, `q5f`).
- **Equal as expected:**
  - a second opening of the same namespace (`q1a`);
  - the outer opening reaching an inline namespace (`q1c2`);
  - a nested namespace holding an existing entity, with the definition in the outer opening (`q1d`);
  - a nested namespace that is listed or absent in the observer (`q1j`, `q1d3`);
  - an existing namespace function defined in an outer opening (`q1l`).
- **Lookup pairs.** All differ. These are the exit codes of the compiled programs, pre then post:

  | Probe | What changes | Pre | Post |
  |---|---|---|---|
  | `q1e` | point of declaration | 1 | 2 |
  | `q1f` | using-directive in the opening | 2 | 1 |
  | `q1g` | existing class's body finds a moved name | 1 | 2 |
  | `q1h` | moved class's body finds an existing overload | 2 | 1 |

- `q1f2`, the same directive in a different opening with the same meaning (2 and 2), is equal.

## Q2: the climb
- **Checked and equal:**
  - an opaque member enum, moved (`q2a`) and existing (`q2a2`);
  - a class nested in a partial specialisation, moved (`q2b`) and existing (`q2b2`);
  - a member template of a member class (`q2c`);
  - a friend declared in the class and defined in an outer opening (`q2d`);
  - a static data member of a nested template (`q2e`);
  - an explicit specialisation of a function template (`q2f`);
  - a nested class template and its partial specialisation (`q2g`);
  - a namespace variable (`q2i`);
  - an explicit instantiation (`q2j`);
  - a member of an explicit specialisation (`q2l`);
  - an existing template specialised for a moved argument (`q2m`);
  - a member of an inline namespace (`q2n`).
- **Not applicable:**
  - The members of a local class, and a friend defined in its class, are written in a function or a class, so they never take the namespace branch (`q2k` is equal).
  - A deduction guide must be in the template's own scope.
  - A member of an anonymous union cannot be defined out of line.
- **Anchor not found:** this gives `None` and falls back to the namespace's own view, which is should-fix 1. It is reachable only for C linkage. Root and Local cannot have a namespace written, and Bad means the key fails anyway.

## Q3: `probe == 0` and numbering
- A probe pass and the final pass cannot disagree here, because the row is never part of a probe key (N4 is equivalent).
- Under probing, `write_ns_in_view` falls back to `write_ref`, which writes the plain (unmapped) view, as probe-writing rule (a) requires. Under numbering it writes `REF_NONE`, as `write_ref` does.
- The new paragraph in §3.4 does not state the condition; it should (see Notes).

## Q4: the audit
I agree with neon's 14 sites, except `templ.rs` `expr_nns`.
- **Pseudo-destructors:** clang rejects every namespace-qualified form: "'N' does not refer to a type name in pseudo-destructor expression", and "no member named '~T' in namespace 'N'".
- **`typename N::T` and `N::template X<>`:** the namespace prefix is either not dependent, or is stripped from a type qualifier by `canonical_nns`.
- **The miss:** `t.N::g()` (should-fix 3).
- **Other sites:**
  - Class `using` declarations name classes. A namespace-scope `using` declaration uses R1.
  - Members of an inline namespace defined in the enclosing opening are covered (`q2n`).
  - `LambdaMangling.context` and `SourceLoc` cannot hold a namespace: a lambda's mangling context is a function, a variable or a data member, and `is_kiln_name` requires a function.

## Q5: macros and `#include`
- **Equal:**
  - a macro that writes the opening (`q5a`);
  - a macro that writes the opening together with the definition (`q5b`);
  - a macro that writes only the qualifier, at file scope (`q5c`);
  - a header included inside the opening (`q5g`);
  - headers that open the namespace through `#ifdef B` (`q5h`).
- **Differ:**
  - from an opening to a file-scope qualifier written by a macro (`q5d`);
  - a macro opening moved to the inner namespace (`q5e`);
  - a header included in the inner opening against the outer one (`q5f`).

## Q6: mutation table
The suite is `--test rules`, `--test owned_lists` and `--lib decl_scope`. I reverted each mutant with `git checkout`, and `src` was clean afterwards.

| Mutant | Shipped dirs that kill it | My probes that change | Result |
|---|---|---|---|
| M1: own view | 12 | 20 | killed |
| M2a: mapped unconditionally | 18 | 28 | killed |
| M2b: mapped by `owned` | 4, including the `lexical-change` guard | 7; `q2h` turns equal | killed |
| M3: no specialisation climb | 1 (`existing-template-spec`) | 2 | killed |
| R1 (WP-172) | 2 (the `block-extern` pair) | – | killed |
| R2 (WP-172) | 1 (`guard-friend`) | – | killed |
| R4 (WP-172) | 1 (`block-extern-in-existing`) | – | killed |
| N1: no climb, the entity's own view | 4 | 6 | killed |
| N2: climb stops at the first class | 1 | 2 | killed |
| N3: `probe_causes` not merged | 0 | 0 | survives, equivalent (note) |
| N4: `probe == 0` dropped in both places | 0 | 0 | survives, cannot be reached (note) |
| N5: `None` falls back to the mapped view | 0 | `q2h` | **killed only by a zz probe** (should-fix 1) |
| N6: every namespace `write_ref` mapped | 97 | many | killed |

## Q7: regressions
All pass.

| Target | Result |
|---|---|
| `slip_digest --lib` | 362 passed, no flake |
| `slip_digest --test rules` | 22 passed; rerun clean, without my probes |
| `slip_digest --test equal` | 7 passed |
| `slip_digest --test differ` | 7 passed |
| `slip_digest --test owned_lists` | 10 passed |
| `slip_cli --test declare` | 45 passed |

## Kiln findings
None.

## Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-209/`:
- `probes/`: the 47 probes, with checked `expect.txt` files, ready to ship as fixtures;
- `mut/`: the mutation scripts (`apply.py`, `run.sh`, `cmp.sh`) and their logs;
- `logs/`: the regression logs;
- `gen/`: the probe generator and the clang check script.

The worktree's `git status --short` is empty, the originals are deleted, and `/build/slip-helper/zz-209` is removed.