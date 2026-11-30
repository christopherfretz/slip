I recommend **not merging** WP-181 (head `ef990c0f`, Kiln pin `040bc36bf`). There are ten wrong answers, the tree build is quadratic (an eight-header libc++ unit had not finished building the tree after 17 minutes), and two contract points need your ruling. The full unfiltered `cargo test -p slip_script` passes.

I could not write `/Volumes/AgentWork/slip-helper/.build/review-181/findings.md`: the tool refuses report files from a subagent. This message is the whole findings document; please save it there if you want the file.

Line numbers are at `ef990c0f`. `tree.rs` means `crates/slip_script/src/kiln_subject/tree.rs`.

## Verdict: do not merge

1. **W1–W10:** the tree invents nodes, misses written nodes, or hangs children under the wrong parent. The inputs are ordinary code: `if (int x = f())`, range-for, a smart-pointer `->`, brace elision, template constructors with mem-initializers, constrained templates, generic lambdas.
2. **MF1 and MF2:** the tree build is quadratic twice over.
3. **W11 and SF2 need a ruling:**
   - spec §6.9 rule 10 throws where 08 §3.1 rule 9 returns null or empty;
   - the T1 parents and parts are transitional but are specified as final.

What holds:
- The five WP mutants are killed.
- Rewritten operators show as written, with the right callee.
- Laziness holds.
- v0 queries do not crash on any node.
- Macro nodes follow the v0 tier rules.

## Wrong answers

Each was found with my probe `zz_dump_cases`, which walks the tree from every root and checks parent/part identity, the part tables, order, reachability and extent nesting. Every input compiles with `clang++-19 -std=c++20` (W10: c++23 or later).

**W1. A condition variable adds an invented `name` node.**
- Repro: `int f(int); void g(int k){ if (int x = f(k)) {} }`. The same happens with `while`, `switch` and `for`.
- Result: besides the declaration of `x`, there is a `name` expression `x` under `statements` with no reference child. It is the implicit use of `x` that Kiln keeps as the condition.
- Location: `tree.rs:488-492`, `:496-500`, `:514-518` push both `cond_var` and `cond`.
- Fix: when `cond_var` is `Some`, do not push `cond`.

**W2. GNU `a ?: b` loses its else branch.**
- Repro: `struct S{int a,b;}; int h(S s){ int q = s.a ?: s.b; return q; }`
- Result: `s.b` is not a node; its references `s` and `b` hang under `q`'s `specifiers`.
- Location: `tree.rs:778-786` takes `kids[1]` as the else branch, but that child is an `OpaqueValueExpr` and gets dropped.
- Fix: the condition is the common expression (the opaque value's source); the else branch is the last child.

**W3. A user `operator->` adds an invented `unary` node.**
- Repro: `struct Q{int v;}; struct Ptr{Q* operator->() const;}; int t5(Ptr p){ return p->v; }`
- Result: `member_access`, then object `unary` (op `other`, extent `p->`, callee `operator->`), then operand `p`. A built-in `->` gives `member_access(object = p)`.
- Location: `tree.rs:1704` classifies `O::Arrow` as `Unary`.
- Fix: make that operator call transparent when it is the base of a `MemberExpr`. If the user `operator->` must be visible, report it through `callee_of` on the `member_access` and say so in the spec.

**W4. Brace elision adds `braced_list` nodes with a null extent.**
- Repro: `struct In{int u; int v;}; struct S{int a; In in; int b;}; S s4{1}; S s5 = {1}; S s2{.a = 1};`
- Result: `{1}` gets an extra `arguments` child, a `braced_list` with a null extent.
- Location: `tree.rs:821-826`, and the designated pass-through at `:582`.
- Fix: drop a list with no written braces (invalid locs, or `written_node` is `None`), passing any written children through to the parent.

**W5. A generic lambda's template parameters are missing.**
- Repro: `auto l = []<class T>(T t){ return t; };` has no `parameter_declaration` `T`.
- Location: `tree.rs:838-848`. `template_info(call_op)` is `None` because `call_op` is the pattern, not the template.
- Fix: find the template whose pattern is `call_op` and walk its parameter list.

**W6. Mem-initializers of a template's constructor are missing.**
- Repro: `struct M{M(int,int);}; template<class T> struct B{ T a; M m; B(T x): a(x+1), m(x,2) {} };`
- Result: no expression nodes for the initializers; the references hang under the constructor's `specifiers`.
- Location: `tree.rs:438`. `ctor_inits` is empty for a pattern.
- Fix: use `Ast::pattern_mem_inits` (Kiln WP-3026).

**W7. Requires-clauses and requires-expression parameters are missing.**
- Repro:
  ```cpp
  template<class T> concept C = sizeof(T) > 0;
  template<class T> requires C<T> T twice(T t){ return t + t; }
  template<class T> T thrice(T t) requires (sizeof(T) > 1) { return t; }
  template<class T> concept D = requires(T t){ t + t; };
  ```
- Result:
  - `C<T>` after `requires` is not a node.
  - The trailing `(sizeof(T) > 1)` is missing.
  - The `T t` of the requires-expression is not a `parameter_declaration`, so its uses refer to a declaration outside the tree.
- Location: `tree.rs:364-368` pushes the constraint only for a `Concept`; nothing reads `trailing_requires`; `tree.rs:903-915` walks only the requirements.
- Fix:
  - push `TemplateParamList.requires` for every template head;
  - push `templates.trailing_requires` for functions;
  - walk the requires-expression's parameters under `parameters`.

**W8. Several written declarations are missing.**
- Repro:
  ```cpp
  template<class T> struct X{ void f(); };
  template<class T> void X<T>::f(){}
  template class X<int>;
  template<class T> struct V{ V(T); };
  template<class T> V(T) -> V<T>;
  ```
- Result:
  - `template class X<int>;` is not a node.
  - The out-of-line `template<class T>` of `X<T>::f` has no parameter `T`.
  - The deduction guide's parameter is missing.
- Location: the skip list at `tree.rs:280-320` and `tree.rs:344-375`.
- Fix: walk outer template parameter lists and the parameters of `CXXDeductionGuide`. Either make the explicit instantiation a node, or list it in §6.9 as "not a node until T3".

**W9. Range-for adds an invented initializer for the loop variable.**
- Repro: `int ar3[3] = {1,2,3}; void r(){ for (int x : ar3) {} }`
- Result: under `x` there is an `initializer` `unary` `dereference` with a null extent, around a `name` with a null extent. This is the implicit `*__begin`.
- Location: `tree.rs:524`.
- Fix: walk the loop variable without its initializer, or drop nodes that `written_node` reports as nothing-written.

**W10. An explicit-object call through `this->` adds an invented dereference.**
- Repro: `struct E{ int get(this const E& s); int h(){ return this->get(); } };`
- Result: object `unary` `dereference`, extent `this`, wrapped around `this_expression` with the same extent.
- Location: `tree.rs:686-690` pushes the first argument as `object` unchanged.
- Fix: strip the implicit `*` (no written token, same extent as its operand) in `unwrap_written_expr`.

**W11 (contract): rule 10 rejects what 08 allows.**
- 08 §3.1 rule 9: "a part the syntax does not have gives a null `info` or an empty sequence, not an error".
- `spec/api.md` §6.9 rule 10 and `crates/slip_script/src/host.rs:780`, `:795` throw `invalid_argument` instead.
- Neon followed the WP's own "Errors" bullet, so the conflict is in the brief, not the implementation.
- My recommendation: follow 08. Keep the throw only for `part::none`, unknown enumerators, and a list part given where a singular one is required (or the reverse).
- `tree/tree-errors` locks in the throw and must change with the ruling.

## Must-fix

**MF1. Reference attachment is O(R·S).**
- Location: `tree.rs:950-1028`, the loop at `:981-1000`. For each unattached reference it scans `spans[..hi].iter().rev()` with no early exit.
- Debug build, `options.written = true`:

  | Input | Nodes | Parse | Tree build |
  |---|---|---|---|
  | gen2500 (one function, 2.5k blocks) | 80k | 1.3 s | 21.1 s |
  | gen5000 | 160k | 2.5 s | 84.8 s |
  | libc++ TU (map, string, vector, algorithm, memory, functional, unordered_map, iostream: 84k declarations, 179k expressions, 95k references) | about 174k | 9.0 s | over 17 min, killed |
  | same libc++ TU with attachment bypassed | 173,894 | — | 2.49 s |

- Fix: sort the unattached references by start, sweep them together with the already-sorted spans, and keep a stack of open spans. The top of the stack is the innermost owner. This is O((R+S) log) and gives the same answer.
- A `break` at the first hit is not enough: the backward scan still passes every sibling span that already closed.

**MF2. A second quadratic, through Kiln (K1).**
- `expr_locs` (`tree.rs:1427`) calls `ExprExtents::written_extent`, then `token_end`, then `next_special`, which rescans the file to the next `\` or `?`.
- Measured with attachment bypassed: many2500 9.6 s, many5000 39 s; gen2500 5.6 s, gen5000 22.6 s. In one profile, 9.3 s of a 10 s walk was inside `written_extent`.
- Slip does not need end bytes to order nodes: it can order by start `Loc` and compute the end lazily, for ties and for `extent_of`.
- At minimum, correct the handback's cost claim and record the dependency on K1.

**MF3. W1–W10.**

## Should-fix

**SF1. Memory is above the WP's "at most 16 bytes per node".**
- `NodeEntry` is 16 bytes, but the `HashMap` index (about 11 B per node) and `by_syntax` (4 B per node) are also kept: about 31 B per node retained (`tree.rs:80-90`).
- Peak is about 90–104 B per node: RSS +8.3 MB for 80k nodes, +14.3 MB for 160k; libc++ +13.7 MB RSS, +17.7 MB high-water mark.
- Fix: dense per-sort `Vec<u32>` maps indexed by arena number instead of the `HashMap`, or state the real figure.

**SF2. Mark the T1 shape transitional.**
- These parents and parts will change in T2–T4:
  - body expressions under `function_declaration.statements`;
  - `member_initializers`;
  - captures;
  - template-argument expressions;
  - references under `specifiers`.
- `part::body` is always null, and `tree/tree-declaration-parts` asserts that.
- No L0 number has to change (ops 52–60 and the explicit enum values have room). But a transform written against T1's `part_of` will silently change meaning.
- Fix: add a §6.9 note and a §14 row saying statements are transparent until T2. Bump `__slip_lib_meta_tree` when T2 lands, and stop asserting `body = null`.

**SF3. `template_declaration` is the union of every kind of template.**
- Location: `tree.rs:1258-1265` and `crates/slip_script/src/tree.rs`.
- Effect: `nodes_of(function_declaration)` misses function templates, and alias templates lack `type`.
- Decide in 08 whether a template is a wrapper around its pattern (with a `pattern` part) before the numbers settle.

**SF4. `entity_of` changed meaning.**
- `crates/slip_script/src/kiln_subject/mod.rs:517` now returns null for `using enum`, `static_assert` and using-directives, against §6.4 rule 4 ("V: entity").
- Parameters are now live declarations (`mod.rs:253-258`), but `declarations_of(entity_of(param))` throws `unsupported`, which breaks the §5.1 round trip.
- Fix: specify both cases, or keep these kinds out of `entity_of`'s domain.

**SF5. Forward declarations are classified as definitions.**
- `struct Fwd;` is `class_definition` and `enum class E2 : int;` is `enum_definition` (`tree.rs:1283-1284`).

**SF6. Two classification errors.**
- A dependent `T t(1, 2)` (a `ParenListExpr`) is `braced_list` with extent `(1, 2)`. Give it its own syntax, or make it construction arguments.
- An aggregate `N::T{a}` is `syntax::cast`, while `T(3,4)` is `construction`. Settle which one 08 means.

**SF7. Tests that pass with the feature broken.**
- `tree-identity` walks only from `namespace_definition` roots over one homogeneous unit and never checks reachability. W1–W10 all pass it.
- `subject_tree::wp181_non_macro_expression_extents` audits only nodes already in the tree, so dropped nodes pass, and so do invented null-extent nodes (W4, W9).
- `tree-operator-callee` checks only user against built-in, not which function and not `operator_of` (R4 survives).
- Nothing tests children whose walk order differs from source order (R1 survives), designated initializers (R3), or a user `operator[]` (R5).
- Fix: turn my probe's checks (reachability, partition, child within parent, order) and the W1–W10 inputs into an api case.

## Notes

- `pack_value` (`tree.rs:64-65`) guards 29-bit overflow only with `debug_assert`; make it a checked error.
- Direct-init construction extents (`p(1, 2.0)`, `u{}`) include the declarator name (K2).
- Simple captures, structured-binding names, attribute expressions, `decltype` operands and array bounds are absent. They belong to T3–T4, and their references sit under `specifiers` meanwhile; SF2 should list them.
- `is_live` (`mod.rs:253-262`) depends on whether the tree is built. It is harmless only because handles cannot be forged; say so in a comment.
- `TWICE(f(1))` gives two `call` nodes with the same extent, and the second has no reference for `f`. This is consistent with the tier rules but deserves a spec sentence.
- The tests live in `tests/api/tree/` rather than `tests/transform/` as the WP said. Neon's reason (lint and runner layout) is sound.

## Answers to the questions

1. **Is the tree exactly what was written?** No.
   - W1, W3, W4, W9 and W10 invent nodes; W2 and W5–W8 miss written nodes.
   - Correct:
     - implicit casts, materialisations, cleanups and default arguments are absent;
     - `!=` gives `operator==` as callee; `<` and `>` give `operator<=>`; reversed `1 == q` keeps the written order;
     - CTAD is a construction;
     - designated initializers pass through;
     - fold expressions, `sizeof...` and requirements are nodes;
     - macro nodes have a null extent when there is no tier;
     - a mid-expression `#include` keeps one parent;
     - every v0 argument and callee is a tree node.
2. **Room for later packages:** no L0 number has to change. Parents and parts will change (SF2), and SF3 and W11 would force table and contract changes if not settled now.
3. **Cost and laziness:**
   - Laziness holds: `tree_expression_tiers` uses `tree.get()`, `api.tree_built` stays 0, and M5 and R2 are killed.
   - Cost fails: the build is quadratic twice over (MF1, MF2), and memory is about 31 B per node retained and about 100 B per node at peak (SF1).
4. **Deliverables and tests:**
   - The operations, the header enums, spec §6.9 and the counter are delivered.
   - The coverage gaps are in SF7. `tree-identity`, `wp181_non_macro_expression_extents` and `tree-operator-callee` all pass with features broken.
5. **Mutants:** table below. The WP's five (neon's table is the same five) are all killed. Of my six, R2 and R6 are killed; R1, R3, R4 and R5 survive every non-zz test, and each survivor is a finding.
6. **Regressions:**
   - `cargo test --no-fail-fast -p slip_script`, unfiltered, passes.
   - Results: lib 17; api 188 passed with 3 pre-existing xfails; subject_calls 82, subject_references 77, subject_entities 56, wire 49, effects 43, script_runner 24, subject_keys 19, budgets 18, header 12, entry 8, identity 7, contexts 5, stack 4, subject_tree 4, examples 3; isolation (1 test, 401 s) and demo also pass.
   - The flaky `counterfactual_oracle` did not fire.

## Mutation table

Each mutant was applied alone and reverted with `git checkout -- <file>`. Every survivor was run against the full api suite, subject_tree and subject_calls.

| # | Mutation | Result | Killing test |
|---|---|---|---|
| M1 (WP) | a child under two parts (`children_of_part` also returns `callee` children) | killed | `tree/tree-identity` ("disjoint-parts: fail"); also `tree-expression-parts`, `tree-implicit-absent` |
| M2 (WP) | an implicit cast as a node (`unwrap_written_expr` keeps `ImplicitCastExpr`) | killed | `tree/tree-implicit-absent`, `tree/tree-parenthesized-is-a-node` |
| M3 (WP) | `nodes_of` in walk order (child sort and `by_syntax` sort both removed) | killed | `tree/tree-nodes-of` |
| M4 (WP) | a member call's object reported as `operand` | killed | `tree/tree-expression-parts`, `tree/tree-identity` |
| M5 (WP) | eager build (`is_live` builds the tree) | killed | `tree/tree-lazy`, `subject_tree::wp181_v0_examples_keep_tree_built_zero` |
| R1 | children not sorted in `flatten` | **survived** | none; my probe shows wrong order for `N::T f()` and `S(): b(2), a(1)` |
| R2 | `tree_expression_tiers` builds eagerly | killed | `subject_tree::wp181_v0_examples_keep_tree_built_zero` (not `tree-lazy`) |
| R3 | designated pass-through removed | **survived** | none |
| R4 | user `!=` reported as `op::equal` | **survived** | none |
| R5 | user `operator[]` object reported as `arguments` | **survived** | none |
| R6 | references attached to the outermost span | killed | `tree/tree-reference-leaf` |
| extra a | `ImplicitCastExpr` arm removed from `unwrap_transparent_only` (`tree.rs:1220`, used only for functional-cast constructions) | survived | minor gap |
| extra b | only the `by_syntax` sort removed | survived | equivalent while children sit inside their parent's extent; not a finding |

## Kiln findings

**K1 (performance): `token_end` per call scans to the next `\` or `?`, so measuring every expression is O(n²).**
- Where:
  - `kiln/crates/kiln_lex/src/token_end.rs:35-65` builds `Lexer::new_in_range(.., pos..len, ..)` for each call;
  - its first token sets `clean_until = next_special(bytes, start)` (`kiln/crates/kiln_lex/src/lexer.rs:520`);
  - `next_special` (`lexer.rs:21-39`) scans to the next `\` or `?`, or to the end of the file.
- `ExprExtents::written_extent` (`kiln/crates/kiln_parse/src/expr_extents.rs:51`) calls it once per expression.
- Reproduction (Kiln only):
  1. Generate a file: `python3 -c "N=5000; print('int f(int a){ int x = 0;'); [print(f'  x = x + a * {i};') for i in range(N)]; print('  return x; }')"`, then the same with N=10000.
  2. Parse each with written extents on.
  3. Call `written_extent` on every `ExprId`.
- Doubling N quadruples the time; it should be linear.
- Proposed fix: bound the clean-run scan to a window (say 4 KiB, extended on demand), or keep a per-file "next special" table.

**K2 (needs a ruling, not yet a defect): construction extents include the declarator name.**
- For `struct P{P(int,double);}; P p(1, 2.0);` the `written_extent` of the `CXXConstructExpr` is `p(1, 2.0)` (likewise `u{}`).
- If spec/ast.md §21 means the construction's own tokens, this is a Kiln gap; otherwise Slip's later edit packages must account for it.

## Housekeeping

- My probes are saved in `/Volumes/AgentWork/slip-helper/.build/review-181/probes/` (`zz_review181.rs`, `zz-v0-on-nodes/`, `zz-callee/`); the originals are deleted.
- The inputs are in `/Volumes/AgentWork/slip-helper/.build/review-181/cases`, `cases2`, `cases3` and `cases4`.
- The mutation scripts and logs are in `/Volumes/AgentWork/slip-helper/.build/review-181/mut/`, and the regression log is `/Volumes/AgentWork/slip-helper/.build/review-181/regress.log`.
- I removed `/build/slip-helper/zz-review181` (the launch prompt's test root; the brief's `zz-181` was never created). That also deleted the generated cost sources; K1's generator line recreates the single-function case.
- `git status --short` in the worktree is empty.