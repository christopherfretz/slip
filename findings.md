**Independent review of WP-185 (API-D1a: tree digest, authentication tree, holed digest, spine and locate; trusted base), neon PR #38 at head `4291ed2c`**

## Verdict
**Do not merge as trusted base.** I found three kinds of wrong answer the brief names, each reproduced:
- holed digests that are equal although something outside the holes changed;
- forged spines that `check` accepts;
- holes larger than the edit.

Untrusted spine bytes can also crash the process. Additivity is fine, and the regressions and neon's 10 mutants all pass.

## Wrong answers (must-fix)

**1. Forged spines pass `check`, because `a(n)` does not commit to the `t`-summaries of pruned siblings.**
- `a_leaf` and `a_merkle` hash `a`, bounds, `any_unknown` and counts, but not the `t` digest or SL₂ matrix of a `Pruned` block.
- So `t_root` is the only thing that binds the pruned matrices. Because SL₂ is associative, an attacker can rewrite two pruned blocks and keep their product.
- Reproduction (`zz_sl2_pruned_siblings_malleable_forgery`):
  - pre-image `void f(){ a(); b(); c(); d(); 40×e(); }`, site `b(); c();` (a ListRun [1..3));
  - post-image `{ a2(); d(); 40×e(); }`;
  - in the honest spine, rewrite the pruned prefix block as `A' = T·S⁻¹·H⁻¹` and one pruned block inside the run as `R' = A'⁻¹·G0·S⁻¹`.
  - Result: `check` returns Ok, and `holed_from_spine` equals the post-image's holed digest, although `a()` became `a2()` outside the hole.
- `copy_source_from_spine` on a list run accepts the same kind of forgery and returns a digest the attacker chose (`zz_sl2_copy_source_run_forgery`).
- Fix: commit each pruned block's `t`-summary (Hash or Sl2) in `a_leaf`/`a_merkle`.
- Spec §15.3's sentence "neither a spine nor an external claim can forge…" is false as written. Design 08 §9.2's "check both roots" is not enough with an associative `t`.

**2. Lambda bodies are missing from `t`.**
- `expand_local_record` (`build.rs` ~1525) skips members whose redeclarations are all IMPLICIT, and a lambda's call operator is implicit.
- Pairs with identical `t`, whose holed digests at an unrelated site `g(1)` are also equal:
  - `[&]{return x;}` vs `[&]{return x+1;}`
  - `[]{return 1;}` vs `[]{return 2;}`
  - a generic lambda body `v` vs `-v`
  - `[a]` vs `[b]`
- Every entity containing a lambda gets `EntityTree.cause = unaccounted ref/no-key`. But no tree API reads `cause`, and spines don't carry it, so verify cannot tell from a spine that the pre-image was indeterminate.
- The differ-corpus probe found 38 such keys.
- Fix: walk the call operator, and make `spine`, `holed` and `check` refuse an indeterminate tree (or carry the cause).

**3. Concept constraint expressions are missing from `t`, with no cause.**
- `concept C = sizeof(T)==4` vs `==8`: `t` and `a` are identical.
- Differ fixtures affected: `TemplateInfo/constraint`, `_/requires-member-pointer-paren`, `o_C` in `_/operands-ord-sites`.

**4. Local class names read by `__func__`, `__PRETTY_FUNCTION__` and `__builtin_FUNCTION()` are missing from `t`, with no cause.**
- `struct X{…X():n(__func__){}}` vs `struct Y…`: `t` equal, holed equal.
- Differ fixtures affected: `_/local-name-{pretty-function,source-location,nested-class,func-of-constructor}`.

**5. An attribute on a block-scope parameter is missing from `t`.**
- `void k(int*p);` vs `void k(int*p __attribute__((nonnull)));` inside `g`: `t` equal (fixture `_/param-attr-block-scope`).

clang++-19 compiled and ran 2–4; outputs differ: `5 1 1 X` vs `6 2 0 Y`.

**6. Holes larger than the edit, when a node's extent is missing or excludes part of its spelling.**
- `void f() { g(1); }` vs `{ g(2); }`, site = insertion at `f(|)`. The hole is the whole entity root, so the holed digests are equal (also through a decoded spine). The same holds for a method `f() const`, and for an insertion after the last parameter (`int x|)`).
- Cause: an empty ParamList has no extent, and a non-empty one is only `int x`, without the parentheses.
- Same class, read off `locate` output (no holed pair run): `VarDecl` extents start at the declarator name (`e`, `q = k`). A range `int e` in a range-`for`, or `int q = k` in an `if`/`switch`, therefore locates to the whole statement and would hide the body.
- `a < b` rewritten through `<=>`, site `b`; post `z < a`, site `a`.
  - The semantic-form `CallExpr` has the extent `a <`. `node_covers` trusts a node's own extent over its bounds, so descent stops at `a < b`.
  - Holed digests are equal although `a` became `z`.
  - Kiln finding K1 below.
- The corpus `locate` probe found 172 such "larger than the smallest written node" results, all in rewritten operators or `template for` expansion statements.
- Slip-side fix: when a child's bounds cover the range but its own extent does not, descend or answer `unaligned`.

**7. Stack overflow on untrusted spine bytes.**
- A 400,000-level `Leaf` chain (about 14 MB, under `MAX_DECODE_ITEMS`) decodes, and `check` rejects it. Dropping it then overflows the 64 MiB `STACK_SIZE` thread (recursive Drop), and the process aborts.
- `locate_in_spine`, called without `check`, also overflows at that depth. 100,000 levels survive.
- Fix: a depth limit in decode, plus an iterative Drop.

## Should-fix
- **In-memory `FullTree` caches are trusted.** `check` recomputes from the shallow fields, but `holed` and `locate` read the cached `t_digest` and `bounds`. A forged root child's cache passes `check` and gives a different holed digest. Only `decode` protects against this; validate the caches or make the fields private.
- **`any_unknown` is never consulted by `locate`.** Spec §15.5 rule 3 says a pruned subtree with `any_unknown` must refuse.
- **Spine places are not authenticated.** 14 of 8,648 single-bit flips were accepted; all were in the places and gave the same holed digest. Places are only bound through the key. Document this or bind them.
- **L2R absorption through a transparent paren chain is not implemented,** though the spec says it is. This fails closed.
- **`spine()` and `locate_in_spine` disagree on zero-length ranges at child boundaries.**
  - `g|(1)` and `x| = h(…)`: the tree path gives Ok, but the spine `spine()` built gets `SpineTooShallow`.
  - My random-entity property test: 3,029 of 11,083 comparisons disagree this way. There were 0 cases where both were Ok and different.
  - This fails closed, but insertions are common.
- **The fallback is not "exactly when the spine exceeds the tree".** A 5,000-term `+` chain falls back to `FullTree` (412 KB). A 20,000-term chain stays pruned at 2.35 MB, while the full tree should be about 1.65 MB if it scales linearly (I did not measure it). The heuristic compares sizes exactly only when pruned entries are at least 25% of tree nodes.
- **`entity_tree` is quadratic on left-deep chains** (debug): 5k terms 2.6 s, 10k 9.5 s, 20k 36 s. The 120k case passed 900 s. Cause: Kiln K2.
- **The attribution table claims "without remainder", but context facts are not in `t`.** Friends, `lexical_ctx`, defaults from a later redeclaration and block-scope function declarations (21 keys with no cause in the probe). The WP's STOP rule says to list such fields; document them and how verify covers them.

## Notes
- No existing stream changed. The diff outside `tree/` is `lib.rs` (+`pub mod tree;`), `tests/map.rs` (the `literal_texts` recursion), and the docs and spec.
- Range-for implicit `cond`/`inc` nodes have `written=true` but no extent. Harmless today.

## Answers to Q1–Q7
- **Q1 (hashing):**
  - Wrong answers 2–5 above.
  - SL₂: p = 2^127−1, and each leaf is `U(u)L(v)U(w)` from tagged hashes of the child's `t`. These are pseudorandom per child, not Tillich–Zémor's fixed generators, so the known word attacks don't apply; a generic collision costs about 2^190.
  - Framing: each child enters as its own domain-tagged `t`, and the list tag includes `s(n)`, so `[a,b]` and `[ab]` differ, and so do a list and a nested list.
  - The weakness is binding (wrong answer 1), not hashing.
  - Hole markers: `expr_hole_digest(ty, vc)` or `hole_digest()`, with run holes count-invariant by design. I found no cross-list collision.
  - Positions: the shared-node test kills identity memoisation. Pattern extents repeated at several positions give `unaligned`.
- **Q2 (locate):**
  - These cases gave the expected answer:
    - an implicit node over a written one gives the written node;
    - `Foo(x)` and equal macro extents give the outer node;
    - zero-length ranges at a child's first and last byte are gaps;
    - after the callee, before `(`, gives the `CallExpr`;
    - a comment inside an argument list is a gap;
    - CRLF, a split `>>`, and a range inside a string literal (gives the literal);
    - `TWICE(a)` is `unaligned`.
  - `CALLG(a)` (callee spelled in the macro body) is `unaligned`, which fails closed.
  - Larger holes: wrong answer 6.
  - I found no case where it returned a hole instead of `unaligned`, but the guard for rule A is untested (R10 survived).
- **Q3 (untrusted spine):**
  - another entity's spine: `TreeRootMismatch`;
  - 0 truncations accepted;
  - padding rejected;
  - a spine that stops above the node: `SpineTooShallow`;
  - flag and extent alterations rejected;
  - a `FullTree` substituted for the pruned spine is accepted, with an equal holed digest (harmless);
  - but the SL₂ forgery is accepted (wrong answer 1), and so are in-memory cache forgeries;
  - property test: no Ok-vs-Ok mismatches.
- **Q4 (bounds, debug build):**
  - 10,000-statement block: spine 1,790 B against a full tree of 1,653,602 B; spine built in 466 ms; decode plus check 0.33 ms; 13 sibling pairs.
  - 5,000-`+` chain: a deep site falls back to `FullTree` (412,070 B, decode plus check 536 ms); the outermost site gets a 392 B pruned spine.
  - Nesting at depth 150/190/199/250: no cause; full trees of 6.4–10.7 kB; holed digests OK.
  - Stack: wrong answer 7.
- **Q5:** `differ` 7/7, `equal` 7/7, `determinism` 9/9 pass. They check against the committed `expect.txt` files, which the PR does not change; I did not re-run them on a main checkout.
- **Q6:** table below.
- **Q7:** `--lib` 364 passed, 4 ignored, no flake. `tree_spine` 33 passed. `map` 21 passed.

## Mutation table
Each mutant was run against `tree_spine`, and against the `--lib tree::` tests if it survived, then reverted with `git checkout`.

| # | Mutant | Result |
|---|---|---|
| N1 | callee left out | killed (`holed_digest_container_shallow_kept`) |
| N2 | hole repeated per element | killed |
| N3 | spine uses `hole_digest` | killed |
| N4a | `check` skips `t` | killed |
| N4b | `check` skips `a` | killed |
| N5 | locate uses `places[0]` | killed |
| N6 | extent left out of `a(n)` | killed |
| N7 | pruned ignored in locate | killed |
| N8 | first-byte insertion inside | killed |
| N9 | identity memo | killed |
| N10 | inner equal-extent node chosen | killed |
| R1 | `a_merkle` drops bounds | **survived** |
| R2 | `a_merkle` drops counts | **survived** |
| R3 | `a_merkle` drops `any_unknown` | **survived** |
| R4 | `a(n)` drops `expr_info` | **survived** |
| R5 | `a(n)` drops flags | killed |
| R6 | L2R absorption off | killed |
| R7 | two covering children, keep first | killed |
| R8 | SL₂ decode accepts invalid | killed (lib) |
| R9 | expr hole ignores value category | **survived** |
| R10 | implicit node returned as hole | **survived** |

The six survivors are test gaps: no test forges pruned bounds, counts, `any_unknown` or `expr_info`, distinguishes hole value categories, or checks the rule-A guard.

## Kiln findings
- **K1:** the semantic-form `CallExpr` of a rewritten comparison has the written extent `a <` instead of `a < b`.
  - Reproduction: `struct R{int r;}; struct X{int i;}; bool operator<(R,int); R operator<=>(X,X); bool f(X a,X b,X z){ return a < b; }`, dumped with `-fkiln-dump-expr-extents`.
  - Expansion statements (`template for`) also have nodes with extents like `e : {1` (differ fixture `ExpansionData/body`); this one is to confirm.
- **K2:** `WrittenExtents::written_first` walks the left spine on every call (`kiln_ast/src/expr_extent.rs:217`). Asking for every node's extent is O(n²) on a left-deep chain.
  - Reproduction: `int f(int x){ return x + x + … (20k terms); }`.
  - Fix: memoise.
- **K3 (to confirm against ast.md §21):** a `VarDecl`'s extent starts at its name, so decl-specifiers belong to no declaration node (`for (int e : v)` gives the extent `e`; `if (int q = k)` gives `q = k`).

## Housekeeping
- Probes are saved at `/Volumes/AgentWork/slip-helper/.build/review-185/zz_review185.rs`; the original is deleted.
- The mutant runner is `/Volumes/AgentWork/slip-helper/.build/review-185/mut/zz_mutants.py`, with results in `/Volumes/AgentWork/slip-helper/.build/review-185/mut/results.txt`; logs are `run-*.log` in `/Volumes/AgentWork/slip-helper/.build/review-185/`.
- `/build/slip-helper/zz-185` is removed, and `git status --short` in the worktree is empty at `4291ed2c`.