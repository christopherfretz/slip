# Re-check 4 of WP-175 (FR4, head `ed5896ad`)

**Verdict: do not merge as trusted base yet.** FR4 closes everything re-check 3 listed: WB1–WB4, MF3/MF4 and SF1. The render harness is sound; I checked six of its images by hand with clang and they match. But the class "one text read two ways" is still open through a shape the new one-text guard cannot see: an opening whose nested namespace exists in one reading of the text but not in another. That gives a plan that does not compile, and it needs nothing more than a `stay` line. One must-fix; the rest are should-fixes and notes.

The six regression commands pass, no run hit status 137 or a `capped-run` kill, `git status --short` is empty, and `/build/slip-helper/zz-175e` is removed.

## Wrong answer

**WC1. A nested opening that exists in only one reading: the stayer's wrap lands inside it.**

Minimal reproduction (two TUs, policy only, no dependency):
- `x.h`:
  ```
  namespace legacy {
  #ifdef V2
  namespace v2 {
  #endif
  struct Y { int v; };
  #ifdef V2
  }
  #endif
  struct Z {};
  }
  ```
- `a.cpp`: `#include "x.h"\nint f(legacy::Y &y) { return y.v; }\nlegacy::Z gz;`
- `b.cpp`, compiled with `-DV2`: `#include "x.h"\nint g(legacy::v2::Y &y) { return y.v; }`
- Policy: `stay legacy::Y`.

What the fold does:
- It returns `x.h@0 Mixed runs=[(51,71)]` and `x.h@29 AllMovers`, in one round with no refusal.
- In `b.cpp`'s reading, the wrap `} namespace legacy { … } namespace acme {` sits inside `namespace v2 {`. So `legacy::v2::Y` becomes `acme::legacy::Y`.

Clang, by hand (`.build/review-175/e/images/nested_policy/`):
- pre `a.cpp`: OK. pre `b.cpp -DV2`: OK.
- post `a.cpp`: OK.
- post `b.cpp -DV2`: `error: no type named 'Y' in namespace 'acme::v2'; did you mean 'acme::legacy::Y'?`
- `static_assert(sizeof(acme::legacy::Y) …)` compiles in the post image: the entity was silently renamed.

Variants, all wrong the same way:
- `-DV2` with S1 (a dependency declares `legacy::Y` in `a.cpp`): `#ifdef` form and macro form (`cfg.h` defines `NS_OPEN` as `namespace v2 {` or as nothing).
- One TU that includes `x.h` twice under different `NS_OPEN`: post `m.cpp:11:7: no type named 'Y' in namespace 'acme::inner'`.
- The inline-namespace forms (`inline namespace v2 {`, as in `ABSL_NAMESPACE_BEGIN`) produce the same plan in the raw dump.

Pinning both readings does not save it. With `stay legacy::Y` and `stay legacy::v2::Y`, both blocks are `Mixed` with the same run (51,71). The block holds a skipped group, so it never becomes `AllStayers`, and the two wraps at one span give `x.h:6:3: extraneous closing brace`.

Why the guard misses it:
- FR4's guard compares only the direct members of **one** block.
- Here the stayer is a direct member of the root block (from `a.cpp`) and the mover is a direct member of the nested block (from `b.cpp`), at the same span.
- It is the same bug class as WB1 and WB2. It is not a regression: FR3 behaves the same.

## Must-fix
- **MF-E1 (WC1).** In the fold:
  - Detect a member span that is a direct member of two different blocks of one file, or a direct stayer of block *i* that lies inside the span of a nested opening *j* it does not belong to.
  - Refuse `include_split` at the root with the root's subtree movers.
  - Set `block_refused` along the chain (as MF-A does) so no wrap is written.
  - Make such a block `AllStayers` once it has no movers, despite a skipped group. Otherwise it never converges (the both-pinned probe).
  - Amend `09` §5.3 `include_split` and `spec/migrate.md` §4.4.
  - Add the three probes above as render tests.

## Should-fix
- **SF-E1. Refusals with no pins can never converge.** When the views disagree and the block has no movers under `--from`, FR4 refuses `include_split` with an empty pin set. Shapes:
  - `x.h` = `namespace legacy {\nDECL\n}` included with `DECL` empty at file scope and `DECL` = `struct Y {};` inside `namespace other`;
  - `namespace legacy {}`, included both ways;
  - an include guard *inside* the namespace, `other` first and file scope second.

  Pinning cannot resolve it, but this fails closed and is not a wrong answer: renaming would break `other::legacy::Y`. The same refusal also fires forever on a block with a skipped group once every member is pinned (guard inside the namespace, file scope first: round 2 refuses again with 0 pins). It is rare, because it needs a header included inside a foreign namespace. Fix: a block with no subtree movers whose views disagree is kept as is (`AllStayers`), not refused.
- **SF-E2, test gap.** Mutant G5 (friend-first entities of a class written outside every opening are not added to `outside`) survives every non-`zz` test. Under it, my `zze_q3_friend_in_outside_specialisation` fails with `unit_unknown`, so it fails closed. Add that probe: `template <> struct legacy::P<int> { friend void fp(P); };` at file scope, with `fp` used.
- **SF-E3.** The `friend_first_declaration` refusal in `09` U4 is not implemented anywhere in `crates`. "Kept as the guard" means a spec-only backstop with no code and no test. Either drop it from the refusal cell, or add a cheap fail-closed check after the fixpoint (each tie link has both ends on one side) with a unit test.

## Notes
- **Q1 / one-text guard.** It fires on `int a, b;`, `struct S {…} s;` and `typedef struct T0 {…} T1;` when one name is pinned. Pinning the other is correct, since one declaration cannot be split, and every post image compiles. The reason is labelled `include_split` where no include is involved; cosmetic.
- **Q2 / tie hubs.** A chain A→B→C→D→E of `friend class` (each first) ties all five: pinning A or E pins every one, and `Other` still moves. A hub such as `friend class Tester;` in many classes joins all of them. That is correct under the M- and U-rules (a qualified friend needs a prior declaration), but plans can be large. Worth a report line counting tie components.
- **Kind-3 format.** No production path persists facts: only tests call `extract_facts` and `publish_facts`. Bump `FACT_BLOB_FORMAT` once a cache exists.
- **Pre-existing design, not FR4.** A root opening written by `LEGACY_BEGIN`/`LEGACY_END` macros always refuses `macro_body` and stays (MF-A/N3). A codebase that opens its root namespace with a macro therefore moves nothing.
- **Mutant G2** (merged inclusions drop `has_skipped_group`) only turns `Mixed` into `AllStayers`. That is conservative and equivalent for correctness.

## Re-check 3's items

| Item | Status |
|---|---|
| WB1 | Closed (`wa2_one_tu_two_views` fails only on requalifying a use, a harness limit; the render test passes) |
| WB2 | Closed (`twice_one_tu_s1_lost` post OK; both orders) |
| WB3 | Closed (`view_inside_foreign_ns`, one-TU form OK) |
| WB4 | Closed (`friend_*`, `hf_ns_redeclared_declared_only` OK) |
| MF3 (MF4 `unit_unknown`) | Closed (`uu_friend_class_policy`, `uu_global_explicit_fn_spec_s2`, `friend_fn_template_declared_only`, `twice_one_tu_macros_no_cond` OK) |
| SF1 | Closed (D7 and D8 killed by `render_sf1_*`) |
| Notes (`P<int>` reason; `.cppm`, `.ixx`, `.cp`) | Closed |
| The class "one text read two ways" | **Open (WC1)** |

The other re-check 3 verdicts are unchanged. The `uu_mapped_signature_*`, `s7_many_dependents` and `hf_defined_one_tu` probes fail only on requalifying uses outside blocks, as before. `zzb_sf2_global_incomplete` fails exactly as it did in re-check 3 (an intended error input).

## Answers to Q1–Q6
**Q1.** Every shape the brief listed holds except the nested-structure one:
- Three inclusions (file scope, in `legacy`, in `other`): all 6 orders refuse, `x.h` stays, `Mine` moves.
- One inclusion empty under a macro, one holding an S2 stayer: both orders give `AllStayers`. With the empty one at file scope and the mover inside `other`: SF-E1.
- `#pragma once`, or a guard around the namespace, with a second inclusion inside `other`:
  - one TU: 1 round, correct either way (the second inclusion is empty);
  - two TUs that disagree: refused and converged.
  - A guard *inside* the namespace: SF-E1.
- Symlinked header, `sub/../x.h` and a symlinked `-I` directory: the views merge under one path and refuse correctly. `#pragma once` through a symlink is included once, as clang does.
- A view outside `--from` reached through `#include MACRO` (owned or read-only macro): refused and converged.
- One-text guard: no over-refusal on valid input. It is escaped by a nested or inline namespace present in only one reading, macro or `#ifdef` (WC1).

**Q2.**
- The tie can make plans large (chains and hubs), but each pin is required by the current rules. It cannot pin everything: components are friend-first graph components.
- It is order-independent: both observer orders give identical stay sets and reasons for 3 policies.
- `friend_first_declaration` is unreachable and unimplemented (SF-E3).

**Q3.** No entity landed in `outside` while sitting inside a covered opening. Checked:
- a local class and a lambda in an out-of-line member definition (stay and move);
- a lambda initialising an out-of-line variable;
- local classes and lambdas inside a function in a `Mixed` block;
- an unnamed namespace inside `legacy`;
- `extern "C++"` around an out-of-line definition;
- a function template's local class;
- a dependency class's member defined in owned code.

All compile pre and post.

**Q4.** FR3 bytes read by FR4 give `Err(Truncated, offset 52, "uv")`, so the fold fails with `BadBlob`: it refuses, it never misreads. No store keeps these facts across runs.

**Q5.** See the table below.

**Q6.** All pass:
- `slip_reduce --test fold`: 33 passed;
- `relocate_fold`: 36 passed, 1 ignored;
- `relocate_render`: 13 passed;
- `slip_model --test migrate`: 6 passed;
- `slip_cli --test pitfalls`: 21 passed;
- `slip_digest --lib`: 362 passed, 4 ignored (no flake).

Hand clang checks agree with the harness on `wb1`, `wb2_d_first`, `mf2_other`, `mf3_spec_move`, `wb4_friend2` and `mf1_header_ifdef_0`.

## Mutation table
Each mutant was reverted with `git checkout -- <file>`.

| Mutant | Result |
|---|---|
| F2 views outside `--from` dropped | Killed: `render_mf2_views_outside_from` |
| F3 friend tie dropped | Killed: `render_wb4_*` (3 tests) |
| F5 one-text guard dropped | Killed: `render_mf1_one_text_two_readings_across_observers` |
| F6 S7 reason echoed | Killed: `render_wb4_friend_redeclared_declared_only` |
| F7 blocks never under `--from` kept | Killed: `render_mf2_views_outside_from` |
| F8 friend function template unmapped | Killed: `render_wb4_variants` |
| D4 hidden friend `all`→`any` | Survived everything, my probes included; equivalent (the tie makes the outcomes agree) |
| D7 / D8 | Killed: `render_sf1_*` |
| G1 merged inclusions drop later members | Killed: `render_mf1_wb2…`, `render_mf1_variants`, `render_mf1_twice…` |
| G2 merged inclusions drop skipped group | Survived; conservative and equivalent for correctness |
| G3 tie does not map the template pattern | Survived; equivalent (`keys.entity` maps the pattern already) |
| G4 `outside` only for explicit instantiations | Killed: `render_mf3_outside_opening` |
| G5 tie's `outside` extension dropped | **Killed only by my probe** (`unit_unknown`, fails closed): SF-E2 |
| G6 a block needs every view under `--from` | Killed: `render_mf2_views_outside_from` |
| G7 tie only for functions | Killed: `render_wb4_variants` |

## Kiln findings
None. Kiln's views, `#pragma once` through a symlink, `..` aliases and macro `#include` all agree with clang.

## Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-175/e/`:
- probes: `zz_probe_175e.rs` (re-check 3's `zz_probe_175b/c/d.rs` were re-run from `d/`);
- logs: `probe1.log` to `probe5.log`, `rerun_zz_probe_175{b,c,d}.log`, and the regressions in `regress.txt` with `regress.*.log`;
- mutants: `mut/` (`spec.json`, `run.sh`, `results.txt`, logs);
- the WC1 hand images: `images/nested_policy/`.