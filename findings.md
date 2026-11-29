# WP-175 fix round 7: re-check h

Head: `a8fa76f88` (holds main `d3740ce0b`, merge `17e9173e3`). Worktree `rev-175c`. All test runs used `SLIP_TEST_ROOT=/build/slip-helper/zz-175h`.

`findings.md` was **not** written. The Write tool refused it ("Subagents should return findings as text, not write report files"), so this message is the findings document.

## Verdict

**Do not merge as trusted base yet.** There is one wrong answer: the post image fails to link, although every image passes the syntax check.

FR7's own rulings hold:
- MF-G1, MF-G2, SF-G1, SF-G2 and SF-G3 all hold.
- Every probe from g and f is right on head.
- M1–M4 are killed by non-zz tests, and the Q8 regressions are green.

The wrong answer is a new member of the class "a construct the extract does not model". A block-scope `extern` declaration, or a block-scope function declaration, names a member of the enclosing namespace. That declaration cannot be requalified, and the extract models no tie for it across TUs.

There is one more should-fix that is a hard error rather than a pin: a namespace-scope anonymous union in the root fails the whole fold. The rest are notes.

## Wrong answers

**WH1 (must-fix): a block-scope `extern` or function declaration is tied to its function in one TU only.**

Tree:
- `x.h` = `namespace legacy {\nint g();\nint h2();\nstruct K { int v; };\n}\n`
- `g.cpp` = `#include "x.h"\nnamespace legacy {\nint g() { extern int x; return x; }\nint h2() { int h(); return h(); }\n}\n`
- `d.cpp` = `#include "x.h"\nnamespace legacy {\nint x = 1;\nint h() { return 2; }\n}\n`
- `m.cpp` = `#include "x.h"\nint main() { return legacy::g() + legacy::h2() + legacy::K{}.v; }`
- Three observers: g.cpp, d.cpp and m.cpp.

Policy `stay legacy::g` plus `stay legacy::h2` (probe `zzh_a4_stay_g`):
- **Plan:** g.cpp is AllStayers, and d.cpp is AllMovers, so `x` and `h` go to `acme`.
- **Pre image:** compiles and links.
- **Post image:** every TU passes `-fsyntax-only`, but the link fails with `undefined reference to 'legacy::x'` and `'legacy::h()'`.
- **Why R7 cannot fix it:** a block-scope declaration names a member of the innermost enclosing namespace ([basic.link]/[dcl.meaning]), and its declarator cannot be qualified.

The same class fails in both directions:
- `zzh_r2_a4_stay_x` (`stay legacy::x`): `x` stays in d.cpp and `g` moves. The link fails with undefined `acme::x`.
- In the nsfirst form, g.cpp has `extern int x;` at namespace scope first and the block declaration after it:
  - `zzh_a4_nsfirst_stay_g`: undefined `legacy::x`.
  - `zzh_a4_nsfirst_stay_x`: undefined `acme::x`.

These are correct:
- no policy (`zzh_a4_none`);
- `stay legacy::K`;
- the same-TU form `zzh_r2_blockfn_stay_g2`, where `hh` is keyed to `g2` and stays with it.

All of these were linked by hand with `clang++-19 -std=c++20 *.cpp`. Images are in `/Volumes/AgentWork/slip-helper/.build/review-175/h/images/zzh_a4_*` and `.../zzh_r2_a4_stay_x`, each with `pre/` and `post/`.

**Cause:**
- `namespace_scope_unit` (`relocate/mod.rs:518`) maps a block-first declaration to its function only in a TU where the block declaration comes first. `ownership.rs:140` takes the first declaration seen.
- In d.cpp, `x` is its own unit, so nothing ties `x` and `g` across TUs. In the nsfirst form there is no tie in any TU.
- So FR7's claim that a block-scope `extern int x;` "now keeps its function `g` with it" (WP-175.md:1039) holds for one TU only.

**Fix:**
- For every block-scope `extern` variable or function declaration whose target is under `--from`, emit a two-way tie: the enclosing unit and the target must have one disposition. Use the friend-ties list or a sibling list (`mod.rs:423` is the model). `check_ties` (`fold.rs:1590`, called at `:935`) already checks both directions.
- Or fold such a pair to a refusal that pins both.
- Add the five probes above as `render_*` tests, with a link step or a check that the pair's dispositions match.

**How common:** rare, but present in LLVM.
- `llvm/lib/Transforms/Utils/LoopUtils.cpp:152-153` declares `extern char &LoopSimplifyID; extern char &LCSSAID;` inside a function in `namespace llvm`.
- Indented `extern` declarations found by grep: 13 in `llvm/lib`, 77 in `llvm/include` (mostly namespace-scope in indented namespaces), 1 in `clang`, 2 in `libcxx/src`, 3 in `libcxxabi`.

## Must-fix

- **MF-H1 = WH1** (`relocate/mod.rs:518`, `ownership.rs:140`, `fold.rs:935` and `:1590`). The fix is given above.

## Should-fix

**SF-H1: a namespace-scope anonymous union in the root is a hard error for the whole run.**
- Tree: `x.h` = `…namespace legacy {\nstruct Y { int v; };\nstatic union { int au; };\nstruct Z { int v; };\n}`, with `a.cpp` using `legacy::Y` and `legacy::Z`.
- **What happens:** the extract passes. The fold then fails with `unit_unknown: owned moving unit legacy::au … is not in any members fact`, under every policy (`zzh_q2_anon_union_{none,stay_y,stay_z}` and `_use_*`).
- **Cause:**
  - Members records `legacy::(anonymous union)` at the union's span, but ownership lists the IndirectField `legacy::au` as its own unit.
  - `check_complete` (`members.rs:845-898`) never sees `au` because it has no `decl_extents` row.
  - So the first-line check misses it, and the second line fails the run.
- The same union inside an unnamed namespace is OK (`zzh_r2_anon_union_unnamed_*`).
- **Fix:** map an IndirectField to the anonymous record's unit in `namespace_scope_unit`, so its `is_unit` is false. Or record the IndirectField keys at the union's span in 3a (`members.rs:430-477`).
- **How common:** 0 grep hits in llvm, clang, libcxx and libcxxabi. It is plausible in old C-style code, and it costs a whole run, not one pin.

**SF-H2: the N2 loop stops at a linkage block** (`members.rs:205-219`, the break at `:207`).
- Tree: `x.h` = `namespace legacy { extern "C++" {\n#include "v.h"\n} }`, with `v.h` = `namespace detail {…}`. The opening in `v.h` gets `in_included_root = false`.
- **Effects:**
  - It bypasses the `any_included_root && Mixed` guard (`fold.rs:1259`).
  - It causes a spurious view disagreement (`zzh_a1_two_contexts_*`).
- **Outcome so far:** every verdict is OK, because the block-span one-text refusal pins the movers. But the fact is wrong, and a later M1 rename could touch a root token through it.
- This place is missing from the implementer's audit table.
- **Fix:** walk through `LinkageSpec` and `Export` parents, as `written_in_from` (`:903`) does.

**SF-H3: a block-first entity cannot be named by policy.**
- **Cause:**
  - `slip_digest::display_name` (`slip_digest/src/names.rs:148`) prints `x`, `h()` and `hh()` bare, because Kiln follows clang's `getQualifiedNameAsString`.
  - The fold then keeps the lexicographic minimum name (`fold.rs:624`, `:652`, `:767`, `:777`).
- **Symptoms:**
  - `stay legacy::h` fails with "names no entity" (`zzh_r2_a4_stay_h`, `zzh_r2_blockfn_stay_hh`).
  - `stay x` also fails (`zzh_r2_a4_stay_x_bare`).
  - `legacy::x` works only because `"legacy::x" < "x"`.
- It fails closed, but the operator cannot pin the very entities WH1 needs pinned.
- **Fix:** qualify block-scope externs and functions by their enclosing namespace in `display_name`, prefer qualified names in the fold's merge, or index every observed name in `resolve_policy` (`fold.rs:1489`).

## Notes

- **N-H1: the completeness check is per key, not per row.** An owned header inside a read-only opening, with a forward declaration of the same key elsewhere, becomes S1 Dependency (`zzh_a3_*`). That is correct, but the dropped row is never checked.
- **N-H2: MF-G2 over-refuses a header in two contexts.**
  - A header with a nested namespace, included inside the root in one TU and at file scope in another, now refuses `include_split` and pins (`zzh_q3c_inc_two_contexts_none`). Before FR7 it moved correctly with no edit.
  - This is conservative, and Q5 found no such shape in LLVM or libc++.
- **N-H3: these are R7 work, not plan errors.** `zzh_q4b_c_linkage_none`, `zzh_q4b_c_braced_none`, `zzh_r2_cdef_none` and `zzh_r2_cdef_stay_z` are WRONG only because the reference rewriter does not requalify the unmarked `cf()`.
  - `cf` is S2, so it stays, and `S` moves.
  - A hand edit to `::legacy::cf()` compiles (`h/hand/cl/post_r7`), which is R7's job (09 §6, §8).
  - With `stay legacy::S` the images compile as they are.
- **N-H4: test gap.** Mutant X1 (`check_complete` skips functions) survives, because the fold's MoverUnknown catches the case instead. `render_sfg2_completeness_fails_closed` (`relocate_render.rs:2761`) should get a function variant and a variable variant that check for the extract's message.
- **N-H5: the accepted survivors still survive, which the brief counts as findings.**
  - G2 (`members.rs:775`) is conservative.
  - G3 (`mod.rs:442`), H2 (`fold.rs:1652`) and R2 (`members.rs:128`) are equivalent. For R2, the body lies inside the extent, so a body that spans inclusions means the extent does too.
  - Either list them as equivalent in WP-175, or add a G2 test.
- **N-H6: harness limits.**
  - The C-linkage marks behind g's 8 OTHERs cannot be keyed.
  - The inline-namespace mark needs `$(legacy::v1::I|legacy::I)`; with that, `zzh_r2_inline_ns_*` is OK.
  - The harness checks syntax only, so WH1 needed links by hand.

## My audit of `members.rs` against the implementer's table

The rows the table lists are correct. It misses these:
1. **`:200-219` (N2 `in_included_root`):** this place is absent from the table (SF-H2).
2. **The `check_complete` row ("entities not their own unit … checked by its own row"):**
   - This is false across TUs for block-first declarations: no tie joins them (WH1).
   - IndirectFields have no row, so the check never sees an anonymous union's members, while ownership calls them units (SF-H1).
3. **`ownership.rs:140`:** taking `is_unit` from the first declaration seen is what makes the tie TU-local. The SF-G2 ruling rests on this behaviour.

Two concerns I checked and refuted:
- Explicit instantiations in a same-file linkage block are recorded at the block's span (`zzh_a2_*`, all OK).
- An owned header inside a read-only opening becomes S1 even with a forward declaration elsewhere (N-H1).

## Status of g's items

- **WG1–WG4:** right on head. g's probes gave 130 OK and 8 OTHER, and the OTHERs are harness marks.
- **MF-G1, MF-G2, SF-G1, SF-G2:** done. M1–M4 are killed.
- **SF-G3:** done. R1 is killed according to the implementer's table; I did not re-run it.
- **N-G1:** fixed. No `§4.3` remains.
- **N-G2, N-G3, N-G4:** unchanged. N-G3 is the `zzf_e_inline_macro_ns` harness artifact. N-G4 is the intended fail-closed of `zzf_wf1_root_by_headers_*`.
- **f's probes:** 53 OK. The only two failing test functions fail on exactly those two probes.

## Answers to Q1–Q8

**Q1 (is the class closed?):** No. The class has two more members:
- block-scope `extern` and function declarations are modelled per TU only (WH1, a wrong answer);
- anonymous unions are modelled inconsistently between members and ownership (SF-H1, a hard error).

The N2 loop is one more skip the table does not list (SF-H2).

**Q2 (is the completeness check complete?):** Every requested construct is OK with no policy, stay Y and stay Z, except the anonymous union (SF-H1):
- hidden friend, friend first declared, friend class;
- using declaration (to `::` and to another namespace), using directive, namespace alias;
- `static_assert`, `asm`, explicit instantiation, member explicit specialisation, enumerators;
- block-scope function declaration (same TU);
- lambdas in a variable, a static and a default argument.

I added these, all OK:
- a typedef of an anonymous struct, an anonymous struct variable;
- an alias template, a concept, a variable template specialisation, a deduction guide;
- an out-of-line member, a local class, a nested class out of line;
- an unbraced `extern "C++"` variable;
- a partial specialisation and a class specialisation;
- an unnamed namespace;
- a `decltype` variable;
- an inline namespace.

On the `is_unit` byte:
- An old blob reads as all units. That can only add checks; it can never pass a check it should fail, and at worst a member specialisation fails closed falsely.
- An old decoder rejects the bytes 2 and 3.
- No `FACT_BLOB_FORMAT` bump is needed (`migrate.rs:44`) under the stated version rule.

The block-scope `extern int x` pair where the side effect is wrong is WH1.

**Q3 (MF-G2's wider view rule):** Everything I probed is right:
- an unrelated namespace (`q3a`);
- `other::legacy` next to the root (`q3b`);
- a view inside a moving run, and the same header in two TUs (`q3c`; the over-refusal is N-H2);
- the root present in one reading only, with no stayer, an S1, an S2 and a policy stayer (`q3d`), all of which refuse and pin;
- the same mixed with unconditional openings (`q3e`).

The `-DO` images were checked by hand.

**Q4 (SF-G1 linkage blocks):**
- **(a)** A block that stays whole with movers inside is correct by 09 §5.3 `linkage_block` plus S6. `zzh_q4a_block_stay_q` pins Y at the block's span.
- **(b)** The C-linkage note was compiled by hand: it is R7 work (N-H3), and `stay_s` compiles.
- **(c)** The libc++abi blocks, each of which is one member that moves whole or is pinned whole by any stayer inside:
  - `cxa_guard.cpp:35-51`: `extern "C" {` inside `__cxxabiv1`, holding 3 functions with visibility macros.
  - `cxa_exception.cpp:176-795`: one large block.
  - `cxa_personality.cpp:172-1311`: an anonymous enum, static functions, an unnamed namespace at `:527-543`, and nested unbraced `extern "C"` declarations.
  - The models `zzh_q4c_cxa_*` are OK.

**Q5 (two ends through one `#include`):** An unbalanced-brace scan covered 7555 files in llvm, clang, libcxx, libcxxabi and the generated `.inc` files. It found 7 hits, all false positives. So MF-G1's conservative rule costs nothing on LLVM and libc++.

**Q6 (earlier probes):** g's and f's probes are as reported above. WC1, WF1 and the linkage MoverUnknown regression are covered by g's `zzg_r3_wg1`/`wg2`, by f's `zzf_wf1_*` (fail closed as intended), and by `render_sfg1_*` and `render_mff1_*`, which pass.

**Q7 (mutants):** Each was reverted with `git checkout -- <file>`. The spec and runner are in `h/mut/`.

| Mutant | Result |
|---|---|
| M1 | killed (`render_mfg1_variants`, `render_mfg1_wg1_wg2_constructs_across_headers`) |
| M2 | killed (`render_mfg2_variants`, `render_mfg2_wg3_open_point`) |
| M3 | killed (`render_sfg1_linkage_blocks_in_the_root`) |
| M4 | killed (`render_sfg2_completeness_fails_closed`) |
| G2, G3, H2, R2 | **survived** (N-H5) |
| X1: `check_complete` skips functions | **survived** (N-H4) |
| X2: `is_unit` always true | killed (model `fact_blob_and_payload_reader_guards`) |
| X3: `in_included_root` never set | killed (`fold_fr3_wa2_mfb_sfa_multi_observer_shapes`, `fold_w1_n2_member_level_includes`) |
| X4: included linkage block dropped | killed (`render_sfg1_linkage_blocks_in_the_root`) |
| X5: `in_linkage_block` off | killed (`render_sfg1_linkage_blocks_in_the_root`) |
| X6: views-disagree refusal off | killed (3 fold tests, including `fold_fr4_view_outside_from`) |

**Q8 (regressions):** All green. Each suite ran alone, and the flaky `counterfactual_oracle` test did not fail.

| Suite | Result |
|---|---|
| `slip_reduce --test fold` | 41 passed |
| `slip_refactor --test relocate_fold` | 36 passed, 1 ignored |
| `slip_refactor --test relocate_render` | 48 passed |
| `slip_model --test migrate` | 6 passed |
| `slip_cli --test pitfalls` | 21 passed |
| `slip_digest --lib` | 368 passed, 4 ignored |

**Compiles:**
- The harness syntax-checked 160 probes in my h files, 138 from g's file and 53 from f's.
- By hand I compiled 26 TU images:
  - nine probes with `-fsyntax-only`, including `-DO`;
  - full links of every `zzh_a4_*` probe and `blockfn_stay_g2`;
  - the C-linkage hand edit.

## Kiln findings

None. The bare names in SF-H3 match clang and are documented in Kiln (`kiln_ast/src/dump/names.rs:597-605`), so that fix is Slip's.

## Housekeeping

- The probes are copied to `/Volumes/AgentWork/slip-helper/.build/review-175/h/zz_probe_175{f,g,h}.rs`, and the originals in the worktree are deleted.
- Logs: `h/probe_{g,f,h1,h2}.log`, `h/regr*.log`, `h/mut/results.txt` and the per-mutant logs.
- Images: `h/images/<tag>/{pre,post}`.
- `/build/slip-helper/zz-175h` and the scratchpad `a.out` are removed. `git status --short` in `rev-175c` is empty.