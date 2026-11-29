I'm not merging FR5 as trusted base yet. FR5's own changes are sound, but asking about nesting through `#include` turned up one wrong answer, WF1. WF1 is pre-existing: FR4's `fold.rs` gives the same failures, and FR5 changed no extract code. If you want to land FR5 now and take WF1 as the next round's must-fix, nothing in FR5 stands in the way.

All five regression targets pass, with no status 137 and no capped-run kill. `git status --short` is empty, the two `zz_` probes are deleted from the worktree, and `/build/slip-helper/zz-175f` is removed.

The harness refused my write of `/Volumes/AgentWork/slip-helper/.build/review-175/f/findings.md`: subagents may not write report files. So this message is the findings document; please save it there if you want the file. The probes, logs and images are in `/Volumes/AgentWork/slip-helper/.build/review-175/f/`.

## Wrong answer

**WF1. A namespace opened by one included file and closed by another: the fold wraps stayers inside a namespace it never sees.**

Minimal reproduction (one TU, no policy, no `#ifdef`):
- `open.h`: `namespace v2 {`
- `close.h`: `}`
- `x.h`:
  ```
  namespace legacy {
  #include "open.h"
  struct Y { int v; };
  int w();
  #include "close.h"
  struct Z { int v; };
  }
  ```
- `a.cpp`:
  ```
  #include "x.h"
  int f(legacy::v2::Y &y) { return y.v + legacy::v2::w(); }
  int fz(legacy::Z &z) { return z.v; }
  namespace legacy { struct Mine {}; }
  legacy::Mine gm;
  ```

What the fold does:
- `w` stays by S2. Round 1 refuses `include_split` at the `#include "open.h"` line and pins `legacy::v2::Y`.
- Round 2 converges with `x.h@0 Mixed runs=[(19,36),(37,66)]`: one wrap around the `#include "open.h"` line, one around `Y`…`w`.
- The facts hold no `v2` opening. `v2::Y` and `w` are recorded as direct members of `legacy`, both at the include span and at their own spans.

Clang by hand (`f/images/zzf_wf1_unconditional_s2_inside/`):
- pre `a.cpp`: OK.
- post `a.cpp`: 3 errors. The stayers are renamed and the mover is misplaced:
  - `no type named 'Y' in namespace 'legacy::v2'; did you mean 'legacy::legacy::Y'`
  - `no member named 'w' in namespace 'legacy::v2'; did you mean 'legacy::legacy::w'`
  - `no type named 'Z' in namespace 'acme'`

Variants:
- **`stay legacy::v2::Y`:** no refusal, 1 round, post fails with 4 errors.
- **Conditional form** (`#ifdef V2` around both includes, two TUs, `stay legacy::Y` or `stay legacy::v2::Y`): pre OK for `a.cpp` and for `b.cpp -DV2`. Post `a.cpp` OK, post `b.cpp -DV2` 3 errors. Checked by hand.
- **`stay legacy::Z`** (Z after the close): refused, the header stays, compiles. The failure needs a stayer inside the unseen opening.
- **Root opening written by headers** (`begin.h` = `namespace legacy {`, `end.h` = `}`):
  - With no stayer, `x.h` gets no block at all. `Y` counts as a mover, so its use becomes `acme::Y`, but nothing moves it: `use of undeclared identifier 'acme'`.
  - With a declared-only `w` in the same header, the fold fails closed with `unit_unknown`.

Cause: `crates/slip_refactor/src/relocate/members.rs:117` and `:145` skip, without a word, any namespace whose extent or body spans files. Its units then go to the enclosing opening.

How common: rare (`ns_begin.h`/`ns_end.h` style, some generated code). But it is silent and it moves stayers.

## Must-fix
- **MF-F1 (WF1).**
  - **Extract:** an owned namespace with an extent or body outside one file marks its enclosing opening (a barrier such as `ForeignOpening`, or a flag). Do not record its units as that opening's direct members.
  - **Fold:** a marked opening refuses `include_split` at its root with the subtree movers, and keeps the root whole once they are pinned.
  - **Fold, mirror of WA3:** an owned mover under `--from` that no members fact records (in an opening or in `outside`) fails closed. Today only stayers are checked (`fold.rs:930`).
  - **Tests:** ship the five `zzf_wf1_*` and two `zzf_q1f_open_close_headers_*` shapes as render tests.

## Should-fix
- **SF-F1. Conflicting block bounds are a hard error, not a refusal** (`fold.rs:701`).
  - Shape: the same `namespace v2 {` closes before `Z` in one configuration and after it in another, three TUs.
  - Every policy, even none, fails with `bad fact blob …: conflicting block bounds at x.h:29`. It fails closed, but the message blames the blob and no pin can repair it.
  - With a single close position (under `#ifndef V2 #else }`), it works.
  - Fix: treat several bounds at one offset as a nesting split at the root. Rare.
- **SF-F2. Test gaps in `nesting_split_roots`.** My mutants H1, H2 and H6 survive every non-`zz` test.
  - H1 (`fold.rs:1597`, check 2 only when the member itself stays) and H6 (`:1585`, no ancestor walk) only remove refusals. On two of my probes they give 1 round instead of 2, and the images still compile.
  - H2 (`:1594`, the span check flags only when every reading stays) changes no outcome anywhere: check 2 covers check 1 on every shape I could build.
  - Fix: either pin the intended behaviour with render tests (`zzf_q2b_stayer_one_reading_inside`, `zzf_q2g_walk_ancestors`), or say in §4.4 that this part is deliberately conservative.
- **SF-F3. Add a per-round assertion to the render harness** (code under Q5). It kills E2 in `relocate_render`.

## Notes
- **SF-E1's root move.** It adds pins in 0 of 137 render cases and 4 of my 52 probes:
  - `zzf_q3_nested_views_root_mover`
  - `zzf_q2f_stayer_in_unconditional_nested`
  - `zzf_q1d_stayer_after_only`
  - `zzf_q1d_all_movers`

  Each ends with the header whole and compiling. These shapes never converged before FR5. Example: `struct M {}` plus a stayer in `namespace detail` under a conditional inline namespace. `M` is pinned although one wrap around the whole conditional region would have let it move. Rare.
- **WA2 (an FR4 rule) on an all-mover nested block.** `zzf_q1d_all_movers` pins a whole header whose ABSL inline-namespace name differs per TU (`lts_1` / `lts_2`), although nothing stays and renaming the root alone compiles in all three readings. One build rarely mixes those names. Pre-existing.
- **Rounds.** A chain of *n* headers takes *n* + 1 rounds; I built 7 (*n* = 6). Every round pins new keys, so it always converges, and `--max-pins` bounds cascades. The harness's 4-round cap would report such a chain as non-converging.
- **Use sites inside kept text** (later R3/R4 edits) would be one text read two ways. That belongs to the use-site pass, not this fold.

## Re-check e's items

| Item | Status |
|---|---|
| WC1 / MF-E1 | **Closed** for every shape the facts record (the 72 variants plus mine). Still open through an opening the facts don't record: WF1, pre-existing. |
| SF-E1 | Closed. No refusal without pins in 137 render cases and 52 probes. |
| SF-E2 | Closed. G5 is killed by `render_sfe2_friend_in_outside_specialisation`. |
| SF-E3 | Closed. E4 and H4 are killed. |
| Re-check e's probe | 20 of 21 pass, as claimed. Both inputs the implementer named really are wrong. `legacy::v2::Y` is not a findable mark name, because the inline member displays as `legacy::Y`. `zze_inline_macro_ns`'s pre image is ambiguous: Kiln reports `m.cpp:10:15: reference to 'Y' is ambiguous`, as clang does. With the inputs corrected, both two-TU inline forms pass (refused, 2 rounds, compile). |

## Answers to Q1–Q7
**Q1. MF-E1 as a class.**
- **Three readings, two names** (`v1` and `v2`): a `stay` on any one `Y` refuses, takes 2 rounds and keeps `x.h` whole. Pinning all three takes 2 rounds. `stay legacy::Z` stays `Mixed` in 1 round and compiles at `-DV=0/1/2` (checked by hand).
- **Opening in one reading only, holding no stayer, next to stayers:** 4 shapes, 1 round each, all compile.
- **Both-pinned across 3 TUs:** 2 rounds, kept whole.
- **ABSL name per configuration, stayer in one configuration:** refused (`include_split` + `macro_body`), 2 rounds, compiles.
- **Close in a different conditional:** works with a single close position. A close position that varies by configuration gives SF-F1.
- **Nesting through `#include`:** a header holding a whole nested namespace is OK. Separate open and close headers give WF1.

**Q2. The narrowing holds.** 14 attack shapes compile pre and post in every reading, 6 of them checked by hand:
- a stayer in the `#else` of the conditional opening;
- stayers touching the opening's lines;
- a stayer in one reading only (after the opening, inside it, or in the root);
- a policy stayer plus an S2 stayer;
- a reading where the span is empty (`#ifdef` and a `DECL` macro);
- inline namespaces two levels deep, both conditional or only the inner one;
- a stayer in an unconditional nested namespace inside the conditional one;
- the ancestor-walk shape;
- one TU including the header twice (typedef mover with S2 stayers, inline and not).

It is stated in `spec/migrate.md` §4.4 and, as the trigger condition, in `09` §5.3. **Recommendation: keep it.** Without it, every all-mover header with a configuration-dependent inline namespace would be pinned whole. WF1 does not depend on it.

**Q3. SF-E1 as broadened.**
- It cannot keep a mover that a view outside `--from` needed: those views record no members and are never migrated. The `zzf_q3_sfe1_*` shapes compile, and the two-TU form refuses with the real mover.
- Extra pins from the root move: counted above (0 of 137, 4 of 52).
- Every round converged. The largest round count I built is 7.
- **Recommendation: keep the broadening**, including the N2 and MF-A paths. It turns every former hang into a compile-safe result.

**Q4. `check_ties`** is reachable only on synthetic input. The S7 loop exits only when nothing is added, pluggable rules included, so every link is already closed in both directions. It cannot reject a valid plan: a forward declaration is the same key, not a link, and no one-way S7 link exists under `09` §4.

**Q5. E2.** Don't render every round: a refused round applies nothing (`09` §11.3). Instead, in `relocate_render.rs` `run()`, just before `let done = seen.is_empty();`, add:
```rust
for part in out.file_parts.values() {
    let bl = &part.blocks;
    for b in bl {
        let nested = bl.iter().any(|o| o.open_offset != b.open_offset
            && o.body_lo <= b.open_offset && b.close_offset <= o.body_hi);
        if nested || !b.refusals.iter().any(|r| r.lo == b.open_offset && r.hi == b.close_offset) { continue; }
        for c in bl.iter().filter(|c| b.open_offset <= c.open_offset && c.close_offset <= b.close_offset) {
            assert!(c.runs.is_empty(), "{tag}: runs at {} under a root refused at {}", c.open_offset, b.open_offset);
        }
    }
}
```
All 27 tests pass on the head. With E2 applied, 10 `render_mfe1_*` tests fail.

**Q6.** See the mutation table.

**Q7. Regressions.**
- `slip_reduce --test fold`: 38 passed.
- `relocate_fold`: 36 passed, 1 ignored.
- `relocate_render` (`SLIP_REQUIRE_ALL=1`): 27 passed.
- `slip_model --test migrate`: 6 passed.
- `slip_cli --test pitfalls`: 21 passed.

I also checked six of the harness's own images by hand with clang; all agree.

## Mutation table
Each mutant was applied alone and reverted with `git checkout -- <file>`.

| Mutant | Result |
|---|---|
| F1–F9 | All killed, as in FR5's own table. |
| G1, G4–G7 | All killed. |
| G2 | Survived everything, my 56 probes included, with identical outcomes. Conservative; confirmed. |
| G3 | Survived everything, my probes included, with identical outcomes. Equivalent; confirmed. |
| E1, E3, E4 | Killed by `fold_fr5_*`. |
| E2 | Killed by `fold_fr5_mfe1_*`. Survives `relocate_render` as it stands; the Q5 assertion kills it there (10 tests). |
| **H1** (mine): check 2 only when the member stays | **Survived.** Only drops refusals; images compile (SF-F2). |
| **H2** (mine): span check only when every reading stays | **Survived.** Identical outcomes everywhere; covered by check 2 (SF-F2). |
| H3 (mine): SF-E1 skipped for blocks with an included or outside view (the N2 path) | Killed: `fold_fr5_empty_nested_refusal_escalates_to_root`, `fold_fr5_sfe1_no_mover_views_disagree_kept`. |
| H4 (mine): `check_ties` one direction only | Killed: `fold_fr5_sfe3_tie_split_fails_closed`. |
| H5 (mine): keep-whole applied to the root only, not its subtree | Killed: `fold_fr5_mfe1_nesting_split_refuses_at_root_and_converges`. |
| **H6** (mine): no ancestor walk in `innermost` | **Survived.** Only drops refusals; images compile (SF-F2). |

## Kiln findings
None. Kiln's ambiguity diagnostic matches clang's. A namespace extent spanning two files is the correct extent; dropping it is Slip's doing (WF1).

## Files
All in `/Volumes/AgentWork/slip-helper/.build/review-175/f/`:
- **Probe source:** `zz_probe_175f.rs`.
- **Probe logs:** `probe1.log` (all cases), `probe2.log` (WF1), `probe_wf1_fr4.log` (WF1 on FR4's `fold.rs`), `probe_e.log` (re-check e's probe).
- **Images:** `images/<case>/{pre,post}`.
- **Regressions:** `regress.txt` and `regress.*.log`.
- **Mutants:** `mut/`.
- **Q5 and instrumentation:** `q5.txt`, `q5.*.log`, `instr.*.log`.
- **Scripts:** `gen/`.