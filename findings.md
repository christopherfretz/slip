I recommend against merging WP-175 FR3 (head `7f759324`) as trusted base. FR3 closes every shape re-check 2 listed, but each of the three bug classes still has open shapes:
- **WB1, WB2:** two inclusions of one header in one TU are collapsed into one.
- **WB3:** a view outside `--from` is not recorded.
- **MF4:** the new `UnitUnknown` guard fires on five valid inputs.
- **WB4:** a spec gap in U4 lets a plan through that cannot be rendered correctly.

The five regression commands pass, the MF-D quadratic mutant is now killed, and the worktree is clean (`git status --short` empty, `/build/slip-helper/zz-175d` removed). No exit 137 and no `capped-run` kills.

Method throughout: re-check 1's rewriter (rename `legacy`→`acme` in blocks that are not AllStayers, wrap Mixed runs), then `clang++-19 -std=c++20 -fsyntax-only` on both images. Multi-round probes add refusal pins for up to 4 rounds. Every "pre" below compiles cleanly.

## Wrong answers

**WB1. One TU, two views of one header (WA2's class within one observer).**
- `x.h`: `namespace legacy {\nstruct Y {};\n}\n`
- `m.cpp`: `#include "x.h"\nnamespace legacy {\n#include "x.h"\nstruct Mine { Y a; legacy::Y b; };\n}\nlegacy::Y g1;\nlegacy::legacy::Y g2;\n`
- The fact keeps only the `["legacy","legacy"]` view (with `incl_root=true`). The members.rs N1 deduplication by `(FileId, open_offset)` drops the file-scope view, so `x.h` is AllMovers with no refusal.
- Post: `m.cpp:4:15: unknown type name 'Y'`. Either rename choice is wrong.

**WB2. Members of one inclusion lost; an S1 class silently moves (WA1's class).**
- `dep/d.h`: `namespace legacy {\nstruct D;\n}`
- `x.h`: `namespace legacy {\nDECL\n}`
- `m.cpp`: `#include "d.h"\n#define DECL struct D { int v; };\n#include "x.h"\n#undef DECL\n#define DECL struct Y {};\n#include "x.h"\nint f(legacy::D &d) { return d.v; }`
- The `x.h` block's fact holds only `Y`, so it is AllMovers. `D` is S1 with `kept=false`, so the `UnitUnknown` guard is skipped.
- Post: `m.cpp:7:31: member access into incomplete type 'legacy::D'`.
- The reverse inclusion order compiles, so the result depends on order.
- Same root cause as WB1: candidates deduplicated by `(FileId, open_offset)` merge inclusions instead of taking the union of their members and views.

**WB3. A view outside `--from` is not recorded.**
- `x.h`: `namespace legacy {\nstruct Y {};\n}`
- `m.cpp`: `#include "x.h"\nlegacy::Y g1;`
- `n.cpp`: `namespace other {\n#include "x.h"\n}\nother::legacy::Y g2;`
- `x.h` is AllMovers and gets renamed, but `other::legacy::Y` is not under the rule.
- Post: `n.cpp:4:8: no member named 'legacy' in namespace 'other'`.
- The single-TU form fails the same way. It should refuse `IncludeSplit`.

**WB4. A friend declared first in every observer, then redeclared (spec gap in U4).**
- `h.h`: `namespace legacy {\nstruct Mine { friend void ff(Mine); };\nvoid ff(Mine);\n}`
- `c.cpp`: `#include "h.h"\nvoid u() { ff(legacy::Mine{}); }`
- No policy is needed: S2 pins `ff` and `Mine` moves.
- U4 assumes "the entity has an earlier declaration", and its `friend_first_declaration` refusal covers only "first in one observer, not another". Neither applies here.
- Hand renderings (`.build/review-175/d/friend2/`):
  - The U4 respelling `friend void ::legacy::ff(Mine);` fails with `no member named 'legacy' in the global namespace`.
  - Leaving the friend unqualified compiles, but `ff(acme::Mine{})` then binds by ADL to a new, undefined `acme::ff`: a silent change of meaning.
- The policy-driven variant fails the same way (`friend/`). Either pin gives `undefined function 'hf'` in a `static_assert`.
- This needs a ruling (coordinator or Fable): tie such a function to its class, or widen the refusal.

## Must-fix
- **MF1 (WB1, WB2):** key candidates per inclusion, and union members and views across inclusions in `BlockAcc`.
- **MF2 (WB3):** record views whose enclosing path is not under `--from`, and refuse when views disagree.
- **MF3 (`UnitUnknown` on valid input).** FR3 turned these from silently correct into errors. Failing closed is right, but the coverage it checks is wrong.
  - `template <> struct legacy::P<int> { int v; };` at file scope, with `stay legacy::P`.
  - `template <> void legacy::fs<int>(int);` at file scope, used.
  - A friend function template, declared only (`template <class T> friend void ft(Mine &, T);`). WA5 is not closed for templates: the unit maps to the template, which is not a member.
  - `x.h` included twice in one TU, under `DECL = void sfn();` and then `DECL = struct Y {};`, with `sfn` used. Same root cause as MF1.
  - `friend class Bar;` alone, with `stay legacy::Bar` (an edge case).
  - Units written only outside any opening, as qualified file-scope declarations, need an accepted status.

## Should-fix
- **SF1, test gaps.** Mutants D7 and D8 survive neon's suite, yet each gives a wrong answer:
  - D7 on a member explicit instantiation written in a macro: post `m.cpp:4:1: no template named 'Q'`.
  - D8 on one two includes deep: post `b.h:1:15: no template named 'P'`.
  - Add `mut_d7_macro_member_ei` and `mut_d8_two_level_member_ei` (in `zz_probe_175d.rs`) as tests.
- **SF2:** the WB4 ruling, then the fold or rule-engine change it calls for.

## Notes
- `P<int>` carries `[S2DeclaredOnly, S7Primary]`, a circular reason. Cosmetic.
- `is_tu_source_path` misses `.cppm`, `.ixx` and `.cp`. It is only a fallback; production uses `observer_file`.
- The `ownership.rs` slow path matches by `(file, line, col)` and then by display name. That is fragile, but held on every probe: macros, read-only macros, constrained overloads with one name.
- The policy entry `stay legacy::helper()` pins every TU-local `helper` by name. Policy cannot tell local units apart.
- **D4 baseline on `mut_d4_friend_redeclared_ro`.** A read-only header names `legacy::Mine` by the unqualified spelling `struct Mine` inside `namespace legacy`.
  - The baseline moves `Mine`. Post: `c.cpp:2:15: invalid use of incomplete type 'legacy::Mine'`.
  - No S-rule covers read-only code naming an owned entity outside a macro body. A dependency that depends on owned code is circular, so this is a spec question, not an FR3 item.
- Re-check 2's N-a, N-c and N-d are untouched. N-b, the alias template, still fails, as expected (R-rules).

## Answers to Q1–Q6
**Q1. Shapes yes, classes no.** Re-check 2's 175b and 175c probes now all compile or fail only on requalification outside blocks. The exception is `w4_alias_template`, which is N-b. Every probe the brief required is fine:
- `extern template` at member level, and at namespace scope of a nested namespace (owned, stay and move);
- an explicit instantiation of a member of a nested class;
- partial specialisations: pinned by S2 while the primary moves, the reverse, and S1 pinning the primary;
- a member explicit specialisation, declared only and pinned;
- variable template partial specialisations;
- a hidden friend defined in one TU and declared only in another;
- three observers, which converges in round 2 after an `IncludeSplit` pins all three views;
- twice-included headers under `#ifdef`.

Open: WB1–WB3, and friend function templates (MF3).

On MF-B:
- The key keeps same-name TU-local entities apart, including a read-only entity versus an owned one.
- One header text that carries `U@h1.h` in one TU and `U@h2.h` in another is resolved conservatively by the span union.
- The declaring file is the first declaration's file, so for a header entity it is the header. That is right: there is one text, so the two TUs' copies must share one key.

**Q2.** Yes, `UnitUnknown` is reachable on valid input (MF3). Under `#include` and macros, the WA3 shapes are fine (`uu_wa3_include`, `uu_wa3_macro`, `uu_wa3_macro_ro`).

The "pre-image key bug": digest `made.post` is the entity's key in the dependency view. Its signature uses mapped owned types, so for example `hash_value(const Mine&)` did not equal the facts' unmapped key. `ownership.rs` is the only consumer of those digest lists; `existing.rs` and the rest use the no-rule `Keys::with_read_only`. The class does not appear elsewhere. Six `uu_mapped_signature_*` probes pass.

**Q3.** No, it cannot pin everything. S7 components are template families only, and cycles are harmless (an explicit instantiation of a partial specialisation's instance gives `P`⇄`P<T*>`). A primary with 20 dependents pins just the family. The propagation is monotone, and four shard orders gave the same root digest (`423116f1…`) and the same stay set.

**Q4.** Debug, with std headers: 76.8 ms at 10 openings (1.70% of parse), 147.1 ms at 1,600 (3.43%), 369.5 ms at 6,400 (7.83%). Without them: ×4.32 and ×4.09 per 4× openings, so linear. The quadratic mutant (per-opening recompute) grew 9.59× and is killed by the 5.2× limit.

**Q5.** 14 mutants, 11 killed by neon's suite. Of the survivors, my probes kill D7 and D8 (SF1). D4 is equivalent on valid shapes.

**Q6.** All five pass:
- `slip_reduce --test fold`: 30 passed;
- `slip_refactor --test relocate_fold`: 36 passed, 1 ignored;
- `slip_model --test migrate`: 6 passed;
- `slip_cli --test pitfalls`: 21 passed;
- `slip_digest --lib`: 362 passed, 4 ignored.

## Re-check 2's items

| Item | Status |
|---|---|
| WA1 | Listed forms closed. The class stays open (WB2). |
| WA2 | Closed across observers. Open within one observer (WB1) and outside `--from` (WB3). |
| WA3 | Instantiation mapping closed. The guard is reachable on valid input (MF3). |
| WA4 | Closed: works both ways, order-independent. |
| WA5 | Closed for functions. Open for friend function templates. |
| MF-A | Closed. |
| MF-B | Closed. |
| MF-C | Closed: prints the trimmed line. |
| MF-D | Closed: quadratic mutant killed at 9.59×. |
| SF-A | Closed. |
| N-a, N-c, N-d | Unchanged. |
| N-b | Unchanged (R-rules). |

## Mutation table
Each mutant was reverted with `git checkout -- <file>`.

| Mutant | Origin | Result |
|---|---|---|
| MF2q, ownership quadratic | re-check 2 survivor | Killed (growth 9.59×) |
| N_WA1, Pass 3b disabled | neon | Killed |
| N_WA3a, canonical for classes only | neon | Killed |
| N_WA4, upward S7 disabled | neon | Killed |
| N_WA5, hidden-friend mapping disabled | neon | Killed |
| N_MFB, local scoping disabled | neon | Killed (6 tests) |
| D1, 3b include branch off | mine | Killed |
| D2, WA2 refusal only for Mixed | mine | Killed |
| D3, primaries dependent left unmapped | mine | Killed |
| D4, hidden friend `all`→`any` | mine | Survived; equivalent on valid shapes |
| D5, MF-A pins the nested subtree | mine | Killed |
| D6, fold local S1 by raw key | mine | Killed |
| D7, 3b macro explicit instantiation "contained" | mine | Survived neon's suite; killed by my probe (wrong answer) |
| D8, include climb stops after one level | mine | Survived neon's suite; killed by my probe (wrong answer) |

## Kiln findings
None.

## Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-175/d/`:
- probes: `zz_probe_175b.rs`, `zz_probe_175c.rs`, `zz_probe_175d.rs`;
- probe logs: `probe_c_b.log`, `probe_c.log`, `probe_d1.log` to `probe_d3.log`;
- regressions: `regress.txt` and its logs;
- mutants: `mut/` (results, the survivors' probe logs, scripts);
- WB4 hand renderings: `friend/`, `friend2/`.