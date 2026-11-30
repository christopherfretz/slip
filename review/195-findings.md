**WP-195 review (PR #59, head `4e9e25878`, diff `111abd0a6..a529fcd34`)**

## Verdict: FIX

I found three wrong-answer classes. All three are silent: the plan is Accepted, `check_spellings` cannot see them, and only clang shows the changed binding. The rules themselves (R1, R2(a)–(d), R3, R4, R7, R9, R12) gave correct results on every probe I ran outside these three classes.

Two side results:
- **Base tests:** 15 of 16 pass. The cost test failed at 1286 ms against its 1000 ms budget (see SF1).
- **Mutants:** 17 of 19 are killed. m14 and m19 survive.

## Findings

**WA1 – An expansion or substitution that is "not of interest", or is skipped by R1, casts no `keep` vote.** One expansion's replace then wins unanimously and rebinds the others. This breaks 09 §9.2 item 1 (every expansion votes at tier-2 body tokens) and spec/edits.md §4.3 (every tier-1 substitution votes). `check_spellings` cannot catch it, because the new spelling does bind the entity it was written for. The cause is that the keep paths in `rules.rs` (R2(0), R2(b) and R1 Skip) set `vote` only when the context or referent is under `from`.

- **p20 (simplest case: one TU, one configuration).**
  - Pre-image: `#define GETX x`; `legacy::x = 1` (mover); stayer `legacy::s(){return GETX;}`; global `f(){int x=2; return GETX;}`.
  - Post-image: `#define GETX acme::x`.
  - clang: `static assertion failed due to requirement 'f() == 2'`.
- **p09 (tier 2, owned header).**
  - Pre-image: m.h has `#define CALL_H helper()`; moved `legacy::f` uses it (resolving to stayer `legacy::helper`), and global `k()` uses it (resolving to `::helper`).
  - Post-image: `#define CALL_H legacy::helper()`.
  - clang: `'k() == 2'` fails.
- **p10 (tier 1).** `DEF(helper())` is substituted into acme and global scopes, and the post-image is `DEF(legacy::helper())`. clang: `'g() == 2'` fails.
- **p11 (R1 Skip casts no vote).** A read-only dep/r.h expansion sits inside `namespace other`, where `helper` binds `other::helper`. clang: `'other::g() == 3'` fails.

**WA2 – The same header bytes under two configurations: one reading keeps without voting, the other replaces.** This is a gap in 09 §3.4's interest test across observers.
- **p12.** Under CFG_A, `Mine` is the class member `Host::Mine`. Under CFG_B it is `legacy::Mine`, reached through `using namespace legacy;`. The post-image writes `acme::Mine::v`. clang: a.cpp `'Host::get() == 2'` fails.
- **p18.** Under CFG_A, `val` is the global `::val`. Under CFG_B it is `legacy::val`, reached through a directive. The post-image writes `acme::val()`. clang: `'get() == 2'` fails.
- **Fix for WA1 and WA2:** every keep at a reference that is written by a macro, or that is in a header shared across observers, casts a vote, whatever its interest.

**WA3 – `UntouchedDirectives` and `UntouchedAliases` in `plan_unit` are unsound on the product path.** Both assume a directive or alias still denotes its pre-image target. That is false when the target is written relative to a moved block. R2(a), R2(c) and R3's alias step all trust the assumption. This could be scoped to M4-R4, but it ships on `plan_unit` now.
- **p17.**
  - Pre-image: a moved block holds `namespace S = sub; f(){return S::y + S::z*10;}`, where `legacy::sub::y = 6` stays. A dependency declares `acme::sub::y = 99`.
  - `S::y` is kept, and after the move it silently binds `acme::sub::y`.
  - clang: `'acme::f() == 6 + 70'` fails.
- **p13 and p14** are the same class but fail to compile instead of silently rebinding: `no member named 'y' in namespace 'acme::sub'` and `use of undeclared identifier 's'`.
- **Fix:** fail closed. Treat a relative target in a moved block as unknown, so R3 or R4 respell from the root.

**SF items**

1. **The cost test is flaky, and it measures memoisation rather than cost.** It failed at 1286 ms in a debug build under load. It cycles about 20 references 300k times, so every decision after the first is a cache hit. It has no refusals, no dependent names and no memory measurement.
2. **`Lookup::Both` that fails R2(b), and `Lookup::Adl`, return `NotApplicable` with no claim and no refusal.** A `Both` that R2(b) keeps also skips R6a (ii) and (iii). These are hand-off risks for M4-R2 and should fail closed until then.
3. **Entries flagged `REF_UNRESOLVED`, and entity `None` without `REF_DEPENDENT`, are dropped silently in `writer.rs`.** I would prefer a refusal or a counted claim.
4. **A captured dependent name gets a non-empty pin set, where §11.3 says `pin none`.** This deviates in the safe direction.
5. **`assert_spelled_obligations_hold` returns early for inline cases**, so `check_spellings` never runs on V1–V12.
6. **The using-shadow keep (`using_shadow_keeps`, `!ent.moves`) assumes the using-declaration still names the same entity.** That fails for a relative qualifier inside a moved block (an M4-R4 dependency). No test covers this path (mutant m14 survives).
7. **p19 is over-refused.** In a stayer, `H{}.operator Mine()` with `Mine` a mover gets `refuse(contested) a.cpp:3:60`. That is safe, but `operator acme::Mine` was writable.

## Answers

**Q1 – wrong answers.** These probes were correct: pre and post both compile and all asserts hold.

| Probe | What it covers |
|---|---|
| p02 | Two views from dependencies: `Dep::id`→`legacy::Dep::id`, `dep_f(0)`→`legacy::dep_f(0)`, `x::dv`→`legacy::x::dv`, `x::mv` kept |
| p03 | Alias to the old root: `L::Mine`→`acme::Mine`, `L::Stay` kept |
| p04 | Inline namespace inside the old root |
| p05 | Elaborated specifiers |
| p06 | Friend respelled `friend constexpr int legacy::peek();`, access preserved |
| p07 | ADL with an argument from each root, and dependent names |
| p08 | Template arguments outside the keep |
| p15 | Base specifier, injected-class-name, designator |
| p16 | Out-of-line definition |

- **p01:** `plan_blocks` refuses a multi-component `--from` whose parent differs from `--to`, so the nested-from case for R2(b) cannot arise.
- **WA1, WA2 and WA3** are the failures (p09–p14, p17, p18, p20).
- **Hidden by a using-declaration in the destination:** p02 and p03 cover this. The relative-qualifier variant is SF6.

**Q2 – refusal completeness.** Every dependent name that needs an edit is refused with `refuse(dependent)`, or `not_owned` in a read-only file (p07: `refuse(dependent) a.cpp:9:37 pin legacy::D`). Pins are the movers in the found set, plus `ctx(p)` when the name is unqualified and `ctx` moves. That matches §11.3, except for the captured-name case (SF4). Gaps:
- `Lookup::Both` and `Adl` that are not applicable are not refused (SF2).
- Mutant m19 survives: a dependent keep whose interest comes only from the found set casts no vote, and no test notices.

**Q3 – `keep` as a vote.** Yes, a `keep` can hide an edit another reference needs, but only in the other direction: missing keep votes let edits through (WA1, WA2). I found no case where a cast `keep` vote wrongly blocked an edit; contested cases refuse. Consulted lookups:
- `is_stay` and `block_decision` record both positive and negative lookups (`engine_every_lookup_consulted` passes, and m17 is killed).
- The capture, directive and alias sources record only through their own implementations. The `Untouched*` defaults record nothing, which is consistent with WA3: they consult nothing.

**Q4 – spelling.** On every probe, the `spelled(K, text)` pieces parse back and bind K (m18, which writes the unit key instead of the referent key, is killed). Gaps:
- `check_spellings` runs only on INDEX fixtures (SF5).
- Macro-written tokens:
  - tier 1 and tier 2 are claimed as whole names (m11 is killed);
  - stringised and pasted names are refused (V8);
  - voting is incomplete (WA1).

**Q5 – over-refusal and cost.**
- **Cost test:** 300k references in 1286 ms debug, which is about 4.3 µs per reference, all memoised, with 0 refusals.
- **LLVM `lib/Support`:** synthetic basis, because the real fold fails (`UnitUnknown` and `overlapping_members` in FloatingPointMode.h, and CommandLine.cpp `extract_facts`; all outside WP-195). Rule `llvm => acme`, Support owned, the rest read-only, debug build.

| TU | References examined | Dependent | Keeps | Edits | Refusals | `plan_requalify` | Per examined reference |
|---|---|---|---|---|---|---|---|
| StringRef.cpp | 68,091 | 8,279 | 1,988 | 164 | 30, all `not_owned` | 222.7 ms | 3.27 µs |
| raw_ostream.cpp | 70,137 | 8,581 | 5,037 | 414 | 31 (30 `not_owned`, 1 `dependent`) | 258.9 ms | 3.69 µs |

- About 15% of the decided references were refused (30 of 194 and 31 of 445), and all but one refusal is `not_owned`.
- Memory: peak memory (VmHWM) stayed at about 104.8 MB with or without the engine, so its own memory cost is below the parse's noise.
- Nothing quadratic: lookups are memoised and the walks are bounded.

**Q6 – mutants.** Each run used `--test requalify --test relocate_blocks` and skipped the cost test.

| Mutant | Change | Killed by (non-`zz` test) |
|---|---|---|
| m01-R1 | Read-only reference to a mover skipped | `variant_v5_r1_per_inclusion_readonly_refused` |
| m02-R2_0 | Local-scope exemption removed | `relocate_blocks::move_out_of_line_qualifier` |
| m03-R2a | Qualifier match always true | `relocate_blocks::move_block_renamed` (and 6 more) |
| m04-R2b | Side test dropped | `variant_v6_unscoped_enum_and_r7_roles`, `variant_v7_inline_ns_written_vs_omitted_and_r4_never_relative` |
| m05-R2c | Directive always reaches E | `variant_v3_r2c_directives_and_r3_aliases` |
| m06-R2d | Builtin not kept | `variant_v12_r2d_builtin_and_r12_crossing_after_r1_before_r8` |
| m07-R3colons | Written leading `::` dropped | `variant_v11_keep_votes_and_whole_name_claims_never_fragments` |
| m08-R3drop | Relative drop without checking the prefix | `variant_v4_multi_component_to_path` |
| m09-R4inline | Inline namespaces written | `m4_r1a_all_index_cases` |
| m10-R7 | Base specifier treated as another package | `variant_v6_unscoped_enum_and_r7_roles` |
| m11-R12 | Claim covers the identifier only | `relocate_blocks::move_nested_form` (and 6 more) |
| m12-R9 | Dependent name needing an edit kept | `variant_v10_dependent_kept_and_qualified_and_readonly` |
| m13-keep | No vote for R2(b), R2(c) or using-shadow keeps | `variant_v11_keep_votes_and_whole_name_claims_never_fragments` |
| m14-Q1shadow | Using-declaration shadow always kept | **SURVIVES** (needs a test where a using-declaration in a stayer names a mover) |
| m15-Q2deplocal | Dependent never refused | `variant_v10_dependent_kept_and_qualified_and_readonly` |
| m16-Q2pins | Dependent pins omit `ctx(p)` | `m4_r1a_all_index_cases` |
| m17-Q3unkeyed | Stay lookup skipped | `fr1_w1_variants_two_views_stayers_and_nested_mover` |
| m18-Q4key | Spelled key is the unit key | `m4_r1a_all_index_cases` |
| m19-Q3depvote | Dependent keep vote ignores found-set interest | **SURVIVES** (needs a dependent name in a macro body, with interest only from the found set) |

## Probe commit

`95bd43e7c` in `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-195`, on top of `b8c9162bd`; not pushed. The file is `crates/slip_refactor/tests/zz_review195.rs`, holding probes p01–p20 plus the ignored test `zz_review195_llvm_support_slice`. Everything is in `/Volumes/AgentWork/slip-helper/.build/review-195/`:
- probe dumps (pre-image, post-image, `result.txt`) in `probes/<name>/`;
- the clang checker `check.sh`;
- mutants and their logs in `mutants.py`, `mutants.out` and `mut-*.log`.

The worktree source is clean, and `/build/slip-helper/zz-review195` has been removed.