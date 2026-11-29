**Verdict: do not merge PR #23 as trusted base yet.**
- This round's code gives no wrong `equal`. Relative depth, forced key mode and the memo bypass hold up.
- One over-refusal predates this round and is still open (MF1). The round reports it as fixed for `o2`/`o2b` and blames Kiln for the rest; both claims are wrong.
- The safety-critical parts of the fix are not pinned by the test suite (SF2).
- If you rule MF1 a tracked follow-up because it predates fix round 2, the round can merge once SF1 and SF2 are fixed.

The write to `/Volumes/AgentWork/slip-helper/.build/review-126/c/findings.md` was refused (subagents may not write report files), so the full text is here.

This re-checks PR #23, head `1c2b2226` (which holds main `2400ecec`), in the worktree `rev-126b`. Every pair was checked with `clang++-19 -std=c++20 -fsyntax-only` on both sides. The probe directories are under `/Volumes/AgentWork/slip-helper/.build/review-126/c/probes/` (side B is `-DB`). The logs are `c/run1.log` to `c/run8.log`, `c/run-noheads.log`, `c/regress.log` and `c/mut/` (mutation summary in `c/mut/summary.txt`).

**How the earlier checks missed MF1:** the differ test harness compares declared units only. Neon's handback ("all 12 `o*` probes now equal") and review b both judged the requalification probes with it, so neither could see a derived `<operands>` unit present on one side only. I re-ran every equal claim below in the **equal** harness.

## Wrong-answer
None new.
- K4 (`n1`–`n5`) is still a Kiln-caused wrong `equal` at Slip's Kiln pin `040bc36bf`, pinned `# pending`. Kiln fixed it in 41741ec90 (#967), which is after the pin (see Q4).

## Must-fix

### MF1. Requalifying a namespace-scope friend class template differs through operand units
This affects friend class templates whose head holds a written name or operand. It is an over-refusal of a valid requalification: clang accepts both sides of every pair below. They pass the differ harness and fail the equal harness:

| Pair | Head content | Equal-harness result |
|---|---|---|
| `q3a` (= the pending `equal/_/wp126-sweep-concept-requires-requalify`) | `requires C<U>` | only in A: `N::X::<operands>`; only in B: `N::S::<operands>` |
| `o2` (review b; neon claimed it equal) | `requires C<U>` | same |
| `o2b` (neon claimed it equal) | `template<C U>` | same |
| `q3b` (in `S<V>`), `q3c` (`template<C U>`), `q3g` (`::C`), `q3i`, `q3m` (`N::C`), `e07` (`template<template<class W> requires C<W> class TT>`), `e07b` (`requires C<TT<int>>`) | concept-ids | same |
| `r1` | `template<int v> requires (v > 0)` | only in A: `N::X::<operands>` |
| `r2` | `template<int n, decltype(n)* p>` | differs: `N::X::<operands>` |

The shape:
```cpp
namespace N {
  template<class U> requires C<U> class X;
  struct S {
    template<class U> requires C<U> friend class X;     // side A
    template<class U> requires C<U> friend class N::X;  // side B
  };
}
```
Member-template forms (`q3k`, `r3`) are equal, because under K4 Kiln makes no redeclaration there.

**Cause.** This is Slip misreading Kiln's tables, not a Kiln defect.
- Kiln `spec/ast.md` §18.3 says "a template: its template-head ... held by the templated declaration", and "Not holders: ... a friend's tag names (held by the class granting friendship)".
- On side A, the unqualified friend redeclares `N::X`, so the names in its head belong to that redeclaration.
  - `operands/ledger.rs` (`build`, :272) gives them to `N::X`'s unit.
  - Nothing that writes `N::X` walks the friend's head, so the names are never claimed. They become unmet names (operand-unit site 9) in `N::X::<operands>`.
- On side B there is no redeclaration, so the names belong to `N::S`.

**Measured** (`c/run-noheads.log`). I used a mutant where `write_friend_heads_key` writes nothing, which is close to main's behaviour.
- Both sides already have their operand units without this round's head writes. That shows the problem predates the round, though I showed it with the mutant, not with a run on main.
- This round's key-form head write (`own_spelling.rs:1302-1312`) claims the NTTP and `decltype` names on side B, so `r1` and `r2` lose `N::S::<operands>`.
- It does not claim concept-ids: `profile_expr`, via `templ.rs:200`, writes the concept as a key without claiming the ledger row. Side A is unchanged.

**The `# pending` label and the round's claims are wrong.**
- `# needs: kiln` in the pending pair's `expect.txt` and in `docs/wp/WP-126.md:370-377` blames Kiln, but the fix belongs in Slip.
- The problem is wider than concept-ids: NTTP names and `decltype` operands hit it too.
- Two statements are false for `o2`/`o2b`: `docs/wp/WP-126.md` fix-round-2 item 2, and `spec/landed/digest/WP-126.md` ("Verified all 46 probe pairs ... all 12 `o*` ... now equal").

**It is not a hidden wrong `equal`.** Slip answers *differ*, so it fails closed.
- Real meaning changes in this form are still caught. Kiln rejects an unqualified mismatch (`q3f`: "requires clause differs"). The qualified forms differ through the friend's head (`q3d`, `q3e`, `q3h`, `r4`).
- So the `# pending` hides an over-refusal only.

**Fix (Slip, where WP-156 operand units meet WP-126):**
- (a) In `ledger::build`, give a row held by a friend's own class-template redeclaration to the friend's unit, not the target's. That is the `FriendTarget::Decl` of a `Friend` declaration whose answer is `FriendFormAnswer::None`.
- (b) Have the friend unit's head write mark the rows inside the friend's head as met, concept-ids included. Either claim the refs that `write_friend_heads_key` writes, or claim every row whose `name_lo` falls inside the friend declaration's head.
  - For (b), the `None` path must write the redeclaration's own head, which Kiln has already checked matches the target's.
- Then both sides put `C` in `N::S::<friend N::X>`, which writes it.
- Add `q3a`, `o2`, `o2b`, `r1`, `r2`, `e07` and `e07b` as equal pairs.
- If you defer this, relabel the pending pair `needs: slip (WP-156 ledger × friend redeclaration holder)` and widen its text to cover NTTP and `decltype` names.

## Should-fix

### SF1. The memo bypass makes friend heads exponential in how often a type is reused
`types.rs:108` sets `use_memo = self.head_depth_base.is_none()`. Every type in a friend class-template head is recomputed with no memo, on both the `None` path and the row path, including types that do not depend on template parameters.

The probe (`c/probes/zz_p_fpow{14,18,22}`):
```cpp
using T{i} = void(*)(T{i-1}, T{i-1});
template<class U, T{n} p> friend struct X;     // side A
template<class U, T{n} p> friend struct N::X;  // side B
```

| n | Equal-harness time |
|---|---|
| 14 | 0.74 s |
| 18 | 8.93 s |
| 22 | **142.95 s** |

- Time grows about 16x for each +4. At this rate n=30 would take hours on a single declaration.
- The same TU without the friend (`zz_p_fctl*`) takes 0.12–0.16 s.
- Class-template specialisations are written by key, so a `P<T,T>` chain stays fast (`zz_p_pow20`: 0.65 s). Function, pointer and array types blow up.

**Fix:**
- Bypass the memo only for types that can hold a template-parameter depth (Kiln's dependent or instantiation-dependent bit). A non-dependent type carries no depth, so the normal memo is correct for it.
- Or memoise in a map keyed by `(raw, no_exc, base)` that lives for one `write_friend_heads_key` call.
- Add the `fpow` shape at a size that times out without the fix.

### SF2. The suite does not pin the fix's safety-critical parts
These mutants pass the whole suite and fail only against my probes:
- **M2** (wrong-equal mutant): `write_head_depth` drops the own/outer flag, so an outer `T` and an own `U` collide.
  - Only `d03` (`template<class T> struct S { template<class U, U v> friend struct N::X; }` against `template<class U, T v>`, clang rejects B) and `d14` (member-nested outer vs own) catch it.
  - The suite's `wp126-sweep-ttp-outer-vs-inner-depth` does not.
  - Add `d03` and `d14` as differ pairs.
- **WA1b′**: drop the requires-clause *content* in a friend's key-form head (`templ.rs:200`, under `head_depth_base.is_some()`) but keep the bit saying a requires-clause is present.
  - The suite's requires pairs (`wp126-friend-class-template-requires{,-inst}`) differ only in whether a requires-clause is present, so they miss it.
  - It is caught only by `d08` (`requires C<W>` against `D<W>` on a template template parameter), and by `q3d`, `q3e` and `q3h` (`C<U>` against `D<U>` or `M::C<U>` on a qualified friend; clang says "requires clause differs").
  - Add `q3e` and `d08` as differ pairs.
- **M4b**: a non-type template parameter's depth is written raw in the profile (`expr_profile.rs:248`).
  - Only `r3` catches it (`template<int v> requires (v > 0)`, member `O<T>::In`, friend in `S<V>`, requalified).
  - Add it as an equal pair.
- **M5**: the canonical template-template-parameter name's depth is written raw (`types.rs:797`).
  - Only `e07c` catches it (`requires (sizeof(TT<int>) > 0)` in `S<V>`, requalified).
  - Add it as an equal pair.

## Notes

### Q1: relative depth is sound
- Within one head the shift is uniform, and outer references keep their absolute depth behind a separate flag.
- Every place that writes a template-parameter depth goes through `write_head_depth`. Grepping `slip_digest/src` finds `templ.rs:177` and `:256`, `types.rs:446` and `:797`, `refs.rs:58`, and `expr_profile.rs:248` and `:252`.

**Equal in the equal harness, clang accepts both sides:**
- Review b's `o1`, `o3`, `o3b`, `o3c`, `o3d`, `o4`–`o8` and `q2_ttp_nested_default`.
- Mine: `e01`–`e06`, `e07c`, `e08`, `e08b`, `e09`, `e09b`, `e10`, `e10b`, `e11`–`e14`, `d16`, `k1`, `k3`, `u3`, `x1`, `q3j`, `q3k`, `q3l` and `r3`.
- These cover:
  - nested template-template-parameter heads 2 and 3 deep, with and without defaults;
  - a friend 2 levels deeper than its target;
  - a member template of a class template inside a class template;
  - a variadic template template parameter, and one with its own requires-clause;
  - a target with partial specialisations;
  - a self-friend through the injected class name;
  - an inline namespace;
  - `template<> template<class U>`;
  - each shape inside a macro and through `#include`.

**Differ correctly, clang rejects side B (16 pairs).** Each gives `changed <S>` and `added`/`removed <S>::<friend …>`.
- Depth or nesting only: `d01` (deeper nest), `d02`/`d02b` (`template<class Q, P>` against `<class Q, Q>`), `d03`, `d04`, `d04b`, `d05` (swapped outer references, 3 member levels), `d10` (macro), `d11` (`#include`), `d13`, `d14` and `d15` (macro, 3 member levels).
- Other mismatches: `d06` (pack 2 deep), `d07` (kind 3 deep), `d08` and `d09` (variadic).
- Kiln rejects side B, as clang does: `d12` (partial-specialisation friend) and `k2`. `k2b` differs.
- `u2` (a new `N::X` against `M::X`) differs correctly.

**Defaults:**
- Leaving a nested default out of the key is safe. clang does not merge nested template-template-parameter defaults across redeclarations: `TT<>` in the definition is rejected either way (scratch test).
- A nested default on the friend only (`d16`) is equal, and clang accepts it.

### Q2: the memo bypass is correct
- While a head is being written (base set), it neither reads nor fills `type_memo`, `type_memo_no_exc`, `unit.types` or `abort_memo`. `aligned_sugar_digest` caches only typedef lists.
- Keys, content, owned and own-lists are computed under `take_types` (`walk.rs:673-682`), which clears `head_depth_base` and `head_key_mode`. Their memos therefore do not depend on the base.
- `const_memo` can fill while the base is set, but constant values hold no template parameters.
- The back-reference node memo ignores the base, but it maps a node to itself, so nothing aliases across nodes.
- M1 (memo always on) fails 10 suite pairs, so the bypass is both needed and pinned.
- Both merge resolutions are sound.
  - `types.rs` keeps the bypass and adds WP-156's `op_refs` on each memo hit inside it.
  - In `rename.rs`, the wp149 rows now assert no differences and no indeterminate unit, plus a negative control; all 10 pass.

### Q3: the pending sweep pair
It is not a Kiln defect and not a hidden wrong `equal`; it is Slip's over-refusal, MF1 above.

### Q4: SF1, SF2 and n1/n2
- **SF1 closed:** a synthetic `EVERY_SPEC` row on a resolved `Function` friend gives `FriendFormFlags/every-spec-resolved` (unit test; removing the guard fails it).
- **SF2 closed:** the dead argument is removed, and a `Class` row with `requires` gives `FriendForm/class-requires` (unit test; removing the guard fails it). The spec and docs say so.
- **n1/n2:** pending, labelled `needs: kiln`, with corrected comment and spec text. They will not come off pending as differ pairs:
  - Kiln 41741ec90 (#967) is after the pin. It makes the member branch record a `Class` row with its own heads, and it reports a mismatch as an error (its test `ill_formed_friend_class_template_row` expects 2 errors).
  - At the next pin move, side B of `n1`/`n2` becomes a Kiln error. So do the active differ pairs `wp126-friend-class-template-head`, `-requires`, `-requires-inst` and `wp126-friend-member-class-template-head-inst`, and every probe here whose side B clang rejects. They need converting to `// errors: yes` or Kiln-rejects pairs.
  - With a row on the member form, `o3*` take the row path, so re-run them in the equal harness at that point.

### The second review's items

| Item | Status |
|---|---|
| WA (K4) `n1`–`n5` | `n1`/`n2` pinned pending; `n3`–`n5` not pinned (same class). Kiln fixed it after the pin |
| MF `o3`/`o3c`/`o8`/`q2` | closed for declared units; `o2`/`o2b` were never equal in the equal harness (MF1) |
| SF1 | closed |
| SF2 | closed |
| B2 | now killed by the suite |
| Notes | unchanged; R2 and R3 still equivalent |

### Other
- **Flaky lib test, not WP-126:** `records::tests::counterfactual_oracle_toggles_beyond_16` failed once in a full `--lib` run with "dependency view … `walk/depth` vs the walk's key carries no cause". It passed 5 times alone, with and without a mutant. It looks like a depth limit that behaves differently under load.
- **Regressions: all green on the clean head** (`c/regress.log`):
  - `slip_digest --lib` (365 passed), `differ`, `equal`, `indeterminate`, `operands`, `tables` and `demand`;
  - `slip_refactor --test rename wp149` (10 passed).
  - There are no `wp126` or `friend` test targets; those pairs live in differ and equal.
  - No test was killed for memory (no status 137, no `capped-run` kill).

## Mutation table
Each mutant was applied alone (`c/mut/mutants.py`) with my probes in the tree. Each was run with `cargo test -p slip_digest --no-fail-fast --lib --test differ --test equal --test indeterminate --test demand`, then reverted with `git checkout`.

| Mutant | Result |
|---|---|
| base (no mutant) | pass |
| B2: the `None` path skips member templates | KILLED (`equal/wp126-friend-member-requalify-*`, 6 sweep pairs) |
| R2: `EVERY_SPEC` bit 0 | survived (equivalent, as before) |
| R3: `DEPENDENT` bit 0 | survived (equivalent, as before) |
| WA1b′: requires content dropped from friend heads | survived the suite; my `d08`, `q3d`, `q3e`, `q3h` kill it (SF2) |
| MF-nested-key-mode (neon) | KILLED (`wp126-friend-ttp-nested-default`, `-member-requalify-ttp-nested-default`, 5 sweep pairs) |
| MF-relative-depth (neon) | KILLED (`-member-requalify-in-tmpl`, `-outer-tmpl`, 9 sweep pairs) |
| SF1 guard removed (neon) | KILLED (unit test) |
| SF2 guard removed (neon) | KILLED (unit test) |
| M1: memo always on | KILLED (10 suite pairs) |
| M2: no own/outer flag (wrong-equal mutant) | survived the suite; my `d03`, `d14` kill it (SF2) |
| M3: `refs.rs` depth raw | survived; it can only be reached through a type-constraint argument naming a template parameter, which carries a concept-id that MF1 already makes differ. Pin it after MF1 |
| M4: profile `D_TEMPLATE_PARM` depth raw | survived; none of my probes reaches it |
| M4b: profile `D_NTTP` depth raw | survived the suite (only the flaky lib test failed); my `r3` kills it (SF2) |
| M5: canonical TTP name depth raw | survived the suite; my `e07c` kills it (SF2) |
| M6: base always 0 | KILLED (suite) |

## Kiln findings (for kiln-helper)
- **K-u1, new divergence.** Slip answers differ here, so there is no wrong answer. Kiln accepts a friend class template that conflicts with a using-declaration's target, and declares a new `N::X`:
  ```cpp
  namespace M { template<class U> struct X; }
  namespace N { using M::X; struct S { template<class U> friend struct X; }; }
  ```
  clang 19 rejects it: "declaration conflicts with target of using declaration already in scope".
- **K1 and K4** are fixed in Kiln 41741ec90 (#967), which is not at Slip's pin `040bc36bf`. Nothing new to send.
- **Q3 is not a Kiln defect:** Kiln assigns the names on both sides by its §18.3 rule. A Kiln-side alternative to the Slip fix would be a feature request: have the `Friend` declaration hold the names in a friend class template's head, in both the qualified and the redeclaring form.

## Clean-up
- `git status --short` in `rev-126b` is empty. All `zz_` copies are deleted and every mutant was reverted.
- The private test root `/build/slip-helper/test-rev126c` is removed.
- I ran `git fetch origin main` in the workspace `kiln/` clone to read #967. Only its remote refs changed.