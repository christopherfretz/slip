I found one new wrong `equal` (rooted in Kiln) and one over-refusal added by the fix round. WA1 itself is closed. The findings file write was refused, so the full text is below; it was not saved to `.build/review-126/b/findings.md`. Every pair was checked with `clang++-19 -std=c++20 -fsyntax-only`. Each probe is a pair directory under `/Volumes/AgentWork/slip-helper/.build/review-126/b/probes/` (side B with `-DB`); outcomes are in `b/run1.log`.

### wrong-answer
1. **An unqualified friend class template that names a member template of an enclosing class: the friend's own head is never read.**
   - **Slip:** `own_spelling.rs:1032-1040`, the `FriendFormAnswer::None` path, writes the *target's* `info.params`. In this form the target is the member template itself, not a redeclaration made by the friend.
   - **Kiln:** `kiln_sema/src/decl.rs:11301` and `:11315-11331`. The `member` branch of `act_on_friend_class_template` takes the friend's head and throws it away. The friend gets no row, and no check is made.
   - **Pairs.** clang rejects side B every time, Kiln accepts both sides, and Slip says **equal**:
     - `n1`: `struct O { template<class U> struct In; struct S { template<class U> friend struct In; }; };` against `template<int U> friend struct In;` (clang: "template parameter has a different kind in template redeclaration").
     - `n2`: the same against `template<class U> requires C<U> friend struct In;` (clang: "requires clause differs").
     - `n3`: as `n1`, inside `template<class T> struct O`, with `O<int>::S s;`.
     - `n4`: target `template<class... U>`, friend `template<class U>`.
     - `n5`: friend `template<class U, class V>` (clang: "too many template parameters").
   - **Not caused by FR1.** These pairs were already equal before the fix round (checked with a pre-FR1-equivalent mutant, `b/run-pre.log`). But the new doc comment at `own_spelling.rs:1020-1023` and `spec/digest-kinds.md` around line 1548 claim this path is covered ("any mismatched head … differs").
   - **Fix:**
     - Kiln (K4 below): check the head against the member template as clang's `CheckClassTemplate` does, or record a `FriendForm` row with the friend's `heads`.
     - Slip: add `n1` and `n2` as `# pending` differ pairs (`needs: kiln`), and correct the comment and the spec text.
     - Refusing this form in Slip would over-refuse valid code: libc++ uses it (`elements_view::__iterator`'s `template <bool> friend class __sentinel;`).

### must-fix
1. **Over-refusal added by FR1: requalifying a friend member class template now differs.** clang accepts both sides. Under the pre-FR1-equivalent mutant all three were **equal**:
   - **`o3c`:** `struct O { template<class U> struct In; template<class V> struct S { template<class U> friend struct In; }; }; O::S<int> s;` against `… friend struct O::In;` now gives `changed O::S` and `added`/`removed O::S::<friend O::In>`.
   - **`o3`:** the same with `template<class T> struct O` and a non-template `S`, plus `O<int>::S s;`. Same result.
   - **`o8`:** `struct O { template<template<class = int> class TT> struct In; struct S { template<template<class> class TT> friend struct In; }; };` against `… friend struct O::In;`. Same result.
   - **Controls that stay equal:** `o3b` (plain `O`, plain `S`), `o3d` (a default on the member), and the namespace forms `o1`, `o2`, `o2b`, `o4`, `o5`, `o6`, `o7`.
   - **Cause:** the two paths write different lists. The `None` path (`:1037`) writes the member template's own head; the resolved row (`:1083-1085`) writes the friend's own head.
     - In `o3c` the friend's head is one template level deeper: `templ::head` and each `TemplateParmInfo` write `depth`.
     - In `o8` the target's nested template-template-parameter (TTP) head is written in unit form, defaults included. `templ.rs:230` picks the form by `w.in_key`, which is 0 at unit level, so "key form, defaults omitted" is not true for nested heads.
     - In `o3` the depths should be equal. I did not isolate the cause.
     - The same nested-default effect makes `q2_ttp_nested_default` differ: `template<template<class> class TT>` against `template<template<class = int> class TT> friend class N::X;`, both accepted by clang. That is conservative, but it is the same bug.
   - **Fix:**
     - Write heads in `write_friend_heads_key` with nested heads in key form (a forced key mode in `templ::head` / `template_parm_info`), and with depth relative to the outermost written head.
     - Or, once Kiln checks heads (K1, K4), write only the target's head on both paths.
     - Add `o3`, `o3b`, `o3c` and `o8` as equal pairs. My mutant B2 (the `None` path skips member templates) survives the whole suite, so this shape has no coverage today.

### should-fix
1. **No guard on flags in the resolved branch.** `own_spelling.rs:1071-1086` ignores every flag except `DEPENDENT`. R2 and R3 are equivalent today only because Kiln sets `EVERY_SPEC` together with `DEPENDENT` (`member_friend.rs:230` and `:383`; `record_instantiated_friend_form` adds `DEPENDENT`).
   - Fix: make `EVERY_SPEC` without `DEPENDENT` indeterminate (`Unaccounted("FriendFormFlags/every-spec-resolved")`).
2. **The WA1b claim does not match the code.** My WA1b, which drops the row's `requires` from `write_friend_heads_key` (`:1141-1144`), **survives**.
   - Kiln never sets `FriendForm::requires` on a `Class` row (the row-building code at `decl.rs`/`friend.rs` around 1022, and `member_friend.rs:226`).
   - A class template head's requires-clause lives in `TemplateParamList::requires`, which `templ::head` writes. So that argument is dead for every caller, and the handback's "WA1b killed" must have mutated something else.
   - Fix: document that the argument is unused, or make a `Class` row that has `requires` indeterminate.

### note
- **WA1: closed.** Re-running the first review's probes `head_qual`, `req_qual`, `req_qual_in_tmpl_inst` and `head_qual_member`, each now differs (`changed S` plus `added`/`removed` of the friend). The `head_rename_ctrl` control stays equal.
- **Q2 attacks all differ, matching clang** (clang rejects side B in each):
  - a non-type parameter's type (`q2_nttp_type`);
  - a TTP's own head (`q2_ttp`);
  - a pack against a non-pack (`q2_pack`);
  - `template<C U>` against `template<class U> requires C<U>` (`q2_constrained_vs_requires`, "type constraint differs"; Kiln rejects the unqualified form);
  - type-constraint arguments (`q2_tc_args`);
  - `sizeof(U)==4` against `==2+2`, `C&&D` against `D&&C`, and `C<U>` against `(C<U>)` (the `q2_req_*` probes, "requires clause differs").
  - A target default `int` against `long` (`q2_default_target`) gives `changed N::X` only. That is correct: the friend side cannot carry a default ("default template argument not permitted on a friend template").
- **Q3 holds** (a resolved `Function` friend writes 0 bytes). The friend's own `FunctionTemplate` redeclaration is its own unit, and Kiln rejects the mismatches.
  - Kiln rejects side B, as clang does, in:
    - `f1`: a requires-clause on the friend only;
    - `f2`: a default on the friend only;
    - `f6`: `C T` against `requires C<T>`;
    - `f4` and `f4d`: a member template of `A<int>` and of `A`.
  - These differ:
    - `f1b`: a trailing requires-clause in a class template;
    - `f3` and `f3b`: `f<>(int*)` against `f<int*>(int*)`, which pick different specialisations by partial ordering;
    - `f4b`: `const`.
  - The `f5` rename control is equal.
- **R2 verdict: equivalent.**
  - `EVERY_SPEC` is set only at `member_friend.rs:230` and `:383`, always with `DEPENDENT`.
  - It is decided by `member_friend_shape(qualifier)` and by `member_friend_head(args)` against the first written head. Both are functions of the written qualifier and heads.
  - Instantiated rows copy the pattern's flags.
  - I could not build a pair that differs in this bit alone.
- **R3 verdict: equivalent.** Inside "unresolved", `DEPENDENT` is clear only in two cases:
  - a specialisation friend in a template, where it equals `friend_spec_dependent(qualifier, ty, args)` (`friend.rs:1182-1201`, `:1248-1260`), all of which are written;
  - a concrete-class special-member friend template (`friend.rs:569-583`), whose qualifier names a different entity from the dependent case.
  - Both verdicts rest on Kiln behaviour, hence should-fix 1. The bits are still written in the real code, so this affects mutation adequacy only, not correctness.
- **Q5: no other reader drops a written part.** I checked three places:
  - `written.rs:620` (`friend_target`), which maps a `DEPENDENT` special-member row to `Decl(entity)`; the `DEPENDENT` branch still catches it.
  - `names.rs:354`, which only prints.
  - The `Friend` content key, which takes in all of `friend_name`'s output.
- **Q6: no existing pair moved.**
  - The two FR1 commits only add pair directories and change no existing `expect.txt`. The 14 `indeterminate` → `differ` moves come from the original PR.
  - The base run passes `--lib`, `differ`, `equal`, `indeterminate` and `demand`.
  - The only new over-refusal is must-fix 1, on shapes the suite does not have.
- **SF2: closed.** SF2a and SF2b are killed by `wp126-friend-ctor-vs-dtor` and `wp126-friend-spec-found-overloads`.
- **SF3: closed.** In each `neg_src` row, the post-image differs from the pre-image only in the friend's target after `edit_back`, so the non-empty differences must come from the friend. I read this code but did not re-run it; the gate covers `rename`.
- **SF4: closed.** The dependent special-member `constexpr` case is pinned `# pending` against Kiln WP-3732. The method case is an active pair.
- No status 137 and no `capped-run` kill in any run.

### Mutation table
Each mutant was applied alone to `own_spelling.rs` and run with `cargo test -p slip_digest --no-fail-fast --lib --test differ --test equal --test indeterminate --test demand`, then reverted with `git checkout`.

| Mutant | Result |
|---|---|
| base (no mutant) | pass |
| WA1a: resolved `Class` row writes empty heads | KILLED by the 4 WA1 differ pairs and `equal/wp126-friend-class-template-requalify` |
| WA1b: drop the row `requires` | **survived** (equivalent, should-fix 2) |
| SF2a: drop `kind` | KILLED by `wp126-friend-ctor-vs-dtor` |
| SF2b: drop `found` | KILLED by `wp126-friend-spec-found-overloads` |
| B1: `None` path writes nothing | KILLED by `equal/wp126-friend-class-template-requalify` |
| B2: `None` path skips member templates | **survived** (my `o3b` kills it; must-fix 1) |
| B3: resolved `Function` row also writes heads | KILLED by `equal/wp126-friend-fn-template-requalify` (N25) |
| B4: write the head count only | KILLED by the 4 WA1 differ pairs |
| B5: heads in unit form | KILLED by `equal/wp126-friend-class-template-requalify` |
| B6: write only when heads are non-empty | survived (equivalent) |
| R2: `EVERY_SPEC` bit forced to 0 | survived (equivalent) |
| R3: `DEPENDENT` bit forced to 0 | survived (equivalent) |
| PRE: B1 plus no resolved head write (pre-FR1 behaviour, probes only) | `o3`, `o3c`, `o8`, `q2_ttp_nested_default` and the WA1 probes all equal |

### Kiln findings
- **K4 (new):** an unqualified friend class template naming a member template of an enclosing class has its head discarded unchecked (`decl.rs:11301`, `:11315-11331`). Kiln accepts `n1` to `n5`; clang 19 rejects each one.
- **K1 (still open):** a qualified friend class template's head is still not checked against its target. Slip's side of it (WA1) now differs.
- **K5 (divergence from clang; Kiln is arguably right):** at instantiation, Kiln rejects these two, which clang 19 accepts, with "friend declaration of 'g' does not match any declaration in 'A<int>'":
  - `f4c`: `template<class V> struct S { template<> template<class U> requires C<U> friend void A<int>::g(U); }; S<int> s;`
  - `f4e`: `template<class V> struct S { template<class U> requires C<U> friend void A<V>::g(U); }; S<int> s;`

`git status --short` in `rev-126b` is empty. I deleted the probe originals from the worktree and the temp `side.h` directory.

Files are in `/Volumes/AgentWork/slip-helper/.build/review-126/b/`:
- `probes/` — every pair directory named above
- `run1.log` — probe outcomes on the fix-round tree
- `run-pre.log` — the same probes under pre-FR1 behaviour
- `mut/` — `mutants.py`, `run.sh`, `summary.txt` and one `mut-*.log` per mutant