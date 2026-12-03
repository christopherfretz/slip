# Design 231r: what proves a template head's substituted entities are covered

Designer: Fable. Written 2026-12-03 08:37 EST. Kiln probed: `origin/main` `89a60edbe`. Slip read: `origin/wp/231-head-rows` `3674890c7` and `origin/main`.

Evidence lives in `docs/design/notes/231r-cxx/` (`measure/` holds the keying-cost script and output) (all checked with `/usr/bin/clang++-19 -std=c++20`):

| File | What it is |
|---|---|
| `cases.py`, `<name>.cpp`, `k/<name>.cpp`, `results.txt`, `dump/` | 32-case matrix. For every case: image A and image B (`-DB`: `n::S::X` renamed to `h`, `Base::X` takes over) both compile; `-DPROOF -DB` fires a `static_assert` on `Base::X`. So every case is "the image compiles and meaning changed". Kiln dumps with keys off and on. |
| `nope.py`, `nope/`, `nope-results.txt` | "Nope twin" of each case: the probed member replaced by a nonexistent one. clang's accept/reject against Kiln's. |
| `k7sweep.py`, `k7/`, `k7-results.txt` | 48 positions of `void_t<typename T::Nope>`, clang against Kiln. |
| `probe/` | `tw1-4`, `pm1-3` (keyed-row completeness), `ex1-4` (row 78 subsumption), `nt*`, `ne*`, `sz*`, `v*`, `ad*` (narrowing probes). |
| `swap/` | The set-semantics proof (`pre.cpp`, `post.cpp`, dumps). |
| `../measure.py`, `../measure.out`, `../measure.json` | Keying cost and miss census on LLVM lib/Support (142 TUs). |

## 0. The answer in one page

1. **The premise "zero rows means nothing substituted" is replaced by a per-frame contract** (§1). A head entity is covered by exactly one of: a `specs()` row, a keyed root (stage a of WP-153), a consumed-or-swept `SpecMiss`, or a named fail-closed cause. Nothing else counts.
2. **There is a trust boundary Slip cannot cross by reading records** (§2). Records can prove Slip saw everything Kiln substituted. They cannot prove Kiln substituted everything the language requires. V1 is mostly this second class: Kiln's alias-CTAD deducibility check never substitutes the alias's defaults, requires-clause or right-hand side (Kiln accepts invalid code clang rejects). No row and no miss can exist for a substitution that never ran. That class is closed by a differential probe (the Nope twin) on every fixture, not by a record.
3. **One rule for misses** (§4): every `SpecMiss` is owed; `decide` pays it or `order()` sweeps it to `<order>`. No filter decides whether a miss matters. This closes V2 and removes mutant R3 rather than killing it.
4. **Partial matching (V3) is not a WP-231 fix-round item.** The keyed table is the right source, but through its **roots** (Form R, already ruled in WP-153), not its rows: I found keyed rows silently incomplete (§3.2). WP-153 stage a starts now as its own package; its Kiln prerequisite has landed and keying costs nothing measurable (§3.3). Meanwhile V3 is a named limit with pinned tripwire tests. A guard is not viable: it would fail 130 of 142 lib/Support TUs.
5. **One interim guard** (§5): any CTAD through an alias template fails closed at `<order>`. It replaces row 78's guard and costs 0 TUs on LLVM (the compile database is `-std=c++17`; alias CTAD is C++20).
6. **A new Kiln defect class, K7** (§2.2): constructs that are instantiation-dependent but not dependent (`void_t<typename T::X> *P`, `noexcept(sizeof(void_t<...>))`) are never substituted in 10 of 48 probed positions. This also verifies wrong images today (on main too). It is a Kiln conformance bug, critical, with 10 repros.

## 1. The coverage contract

"Row" means a `WrittenRefs::specs()` row. "Miss" means a `spec_misses()` entry. Column "Slip answers" is what the digest does today plus what this design adds. Evidence names are files in `cxx/`.

| # | Frame / entity | What Kiln does today (89a60edbe) | The record that proves coverage | Slip answers where it is absent | Evidence |
|---|---|---|---|---|---|
| 1 | **Instantiation** of a class, function, variable, alias template or member: defaults, requires, type-constraints, NTTP types, bodies | Row per substituted written name, keyed by the innermost specialisation; a miss when the pattern node is a guess | Row | Miss ⇒ `kiln/spec-row-miss` on the unit, or `<order>` by the sweep (§4) | `inst_class_default`, `inst_alias_explicit_ag8` (1 row each); `r3a_macro_explicit`, `probe/pm3` (miss) |
| 2 | **Default-argument check** (`DefaultArgChecking`) | The check frame itself has no key, but the substitution runs in a nested `PriorArgSubstitution`/`DefaultTemplateArg` frame that has one | Row (through the nested frame) | as row 1 | `dc_ttp_default`, `dc_nttp_default_raw` (1 row each); Nope twins agree with clang |
| 3 | **TTP matching** (`PartialOrderingTtp`), TTP heads and TTP argument defaults | Same as 2 | Row | as row 1 | `ttp_head`, `ttp_arg_default` (1 row each) |
| 4 | **Partial-specialisation matching** (`PartialSpecDeduction`): class, variable, member partial, use from a function template | Keys off: nothing. Keys on: a `PartialMatch` key with roots; rows under it, **silently incomplete** (§3.2) | The key's **roots** (`subst_root`, `Args` slots keep sugar), read by WP-153 stage a (Form R) | Until stage a: **named limit** `partial-match-outcome-only` in `digest.md` §2.3, pinned by tripwire tests. No guard (cost, §5.3) | `ps_class`, `ps_var`, `ps_member`, `ps_in_fn`, `ps_macro`: 0 rows, 0 miss, 1 keyed row; `ps_macro_twice`, `probe/tw1`, `tw3`, `pm1`, `pm2`: key committed with 0 rows and no miss |
| 5 | **Alias-CTAD deducibility** (alias default, requires-clause, NTTP default, alias of alias, dependent right-hand side) | **Never substitutes.** `alias_deducible` checks a default exists; constraints and RHS are erased. Accepts invalid | None can exist | Guard G1: `kiln/alias-ctad-deducibility` at `<order>` (§5.1), until WP-4189 | `bg_alias_default`, `bg_ag1_requires`, `bg_ag2_nttp_default`, `bg_ag4_alias_of_alias`, `bg_ag6_rhs`: 0 rows, 0 miss; Nope twin: clang rejects, Kiln accepts |
| 6 | **Building deduction guides** for an alias (`BuildingDeductionGuides`): a source guide's parameter made concrete by the alias RHS; `explicit(expr)` made non-dependent (row 78) | Substitutes (Nope twin rejected) but the frame has no key: 0 rows, 0 miss | None today | Guard G1 (subsumes row 78's guard) | `bg_alias_concrete_guide`, `probe/ex3` |
| 7 | **Building guides for a class** (non-alias): member guide of an outer template, nested implicit guide, `explicit` | Rows, keyed to the outer class specialisation | Row | as row 1 | `bg_member_guide_outer` (2 rows), `bg_nested_implicit_outer` (1), `probe/ex1`, `ex2`, `ex4` |
| 8 | **Implicit guide** default template argument / `explicit` | A miss keyed to the implicit guide's specialisation (`<deduction guide for D>`), sometimes with a row too | Miss (today); row (WP-4190, reach) | `kiln/spec-row-miss` at `<order>` by the sweep | `bg_gic2` (V2: 0 rows, 1 miss), `bg_implicit_default` (1 row, 1 miss) |
| 9 | **Failures** (SFINAE, a non-viable candidate, a not-completed key) | No row (§18.9.1) | None needed | Nothing. A failed substitution contributes only its outcome, and the outcome is observable: overload results, the chosen partial, the chosen specialisation are operands of the unit that used them. A failure that becomes a success in the image changes one of those. (The same named limit as row 4 applies where the outcome is itself a partial match.) | Nope twins of rows 1–3; `k7/` controls |
| 10 | **Reused alias specialisation** | Rows on first formation only, keyed by the alias template | Row, as a **set** per alias template | Named limit `spec-rows-set-semantics` (§3.4): a transformation that permutes which specialisation resolves to which entity, leaving the set equal, verifies. Closed by §18.14 stage 4 (Alias keys) | `alias_reused` (1 row); `swap/` (PROOF fires on post; Kiln row sets equal pre and post) |
| 11 | **Non-first redeclaration heads** (class head, function template head, member template, `noexcept`) | Rows carry the first declaration's entries | Row on the first declaration, plus the existing redeclaration-equivalence operand: a later head that diverges from the first is ill-formed or a different entity, and the pattern digest covers written divergence | as row 1 | `redecl_class_head`, `redecl_fn_head_raw`, `redecl_member_tmpl_head`, `probe/ne5` (1 row each) |
| 12 | **Friends** declared in a class template | Rows under the class instantiation | Row | as row 1 | `friend_fn_template` (2), `friend_fn_plain` (1) |
| 13 | **Instantiation-dependent, non-dependent** constructs (K7): NTTP *type* `void_t<typename T::X> *`, `noexcept(...)` operand, `explicit(...)` of a constructor template | **Never substitutes** in 10 positions | None can exist | No record-based answer. Kiln fix KR-D (critical). Optional guard G2 for the NTTP-type position only (§5.2) | `dc_nttp_default`, `redecl_fn_head`, `redecl_noexcept`; `k7-results.txt` |

Reading the table: rows 1–3, 7, 11, 12 are already sound at the head. Rows 8 needs only §4. Rows 5, 6 need G1 now and WP-4189 later. Row 4 needs WP-153 stage a. Row 10 is a limit to name. Row 13 is Kiln's.

## 2. The trust boundary

### 2.1 Two different failures look identical in a dump

"0 rows, 0 misses" has two causes, and they need different owners:

- **C1: Kiln substituted, in a frame with no key.** `Sema::written_row_keys` (`kiln_sema/src/written_keys.rs:400`) returns `None` when there is neither a spec key nor a key scope, and the recording site drops the resolution. Rows 4 (keys off) and 6. A record contract fixes this (KR-A).
- **C2: Kiln never performed the substitution.** Rows 5 and 13. No contract on records can reach it, because the code that would note the record does not run.

The **Nope twin** separates them mechanically: replace the probed member by one that does not exist. If clang rejects (or SFINAEs to a different result) and Kiln accepts, Kiln never substituted (C2). If both reject, Kiln substituted and only the record is missing (C1). `nope-results.txt`: 8 of 32 diverge, exactly rows 5 and 13.

Consequence for the design: Slip's soundness statement is "verify rejects every image whose meaning changed **as Kiln computes meaning**, and Kiln's substitution set equals the language's on the tested positions". The second half is Kiln conformance, and is held by Nope twins in both projects' suites. This must be said in `digest.md` (§8), because WP-231's text claimed more.

### 2.2 K7 (new): CWG 1558 shapes are not substituted

`void_t<typename T::X>` is a non-dependent type (`void`) that is instantiation-dependent. Kiln treats it as plain `void` in some positions and skips substitution. Position sweep, `k7-results.txt`, 48 positions:

- Kiln fails to substitute, clang rejects or SFINAEs (10): NTTP type in a class, variable, alias, member and concept template head; NTTP type of a function template and of a pack (clang SFINAEs to the other overload, Kiln picks the wrong one and then errors); `noexcept` operand of a function and of a member; `explicit(...)` of a constructor template.
- Reverse (2, clang accepts, Kiln rejects): `alignas` on a member, a base-specifier argument. clang-compatibility only; no soundness effect.
- 36 positions agree.

This verifies wrong images at the head **and on main** (`dc_nttp_default`, `redecl_noexcept`: PROOF fires, 0 rows, 0 miss). The old head-gap machinery caught the NTTP-type position only by accident (it flagged every head with dependent entries); so that single position is a regression against main, and the reason G2 exists as an option.

The spelled-out form `typename T::X *P = nullptr` is fine (`dc_nttp_default_raw`: 1 row). I found no `void_t<...> *` NTTP shape in libstdc++ 14 or LLVM ADT/Support by grep, so the migration's exposure is low; correctness still requires the Kiln fix.

## 3. Kiln records

### 3.1 A general contract is better than per-frame requests (KR-A)

Yes, with a precise scope. Ask Kiln for one invariant, enforced at the single funnel:

> At every §18.9.4 recording site, a covered written name that resolved to a concrete result during a substitution yields **exactly one** of: (a) a `specs()` row, (b) a keyed row under an open key scope, (c) a `SpecMiss`, or (d) nothing, under a documented exemption: the substitution failed (SFINAE or a hard error), or the trial is diagnostic-only and its result is discarded.

Implementation is local: the `None` arm of `written_row_keys` notes a miss instead of dropping. The miss is keyed to the nearest written template declaration on the instantiation stack (§6).

Why this is the right shape:
- It turns class C1 from "a list of frames someone must remember" into an invariant with one enforcement point. A frame kind added to Kiln next year is fail-closed in Slip on the day it lands.
- Per-frame rows then become **reach** work (turning a miss into a row), scheduled by measured cost, never soundness work.

Two limits on it:
- **`PartialSpecDeduction` with keys off must stay exempt** until Slip reads keys. 130 of 142 lib/Support TUs commit a `PartialMatch` key with rows; a miss for each would fail the whole library closed. With keys on, the keyed scope is the record (and KR-B makes it honest). So the exemption is "keys off"; once Slip always runs keys on (WP-153 stage a), the exemption is unreachable and can be deleted.
- It does nothing for C2. KR-C and KR-D are separate.

A per-frame "complete" bit is strictly weaker than a miss (it says the same thing with a new record kind Slip must learn), so: no.

### 3.2 The keyed table for partial matching: roots yes, rows no (KR-B)

With `-fkiln-written-ref-keys`, each of the four V3 repros gets `key=partial:PS<n::S, void>` and one keyed row. But the keyed rows are not complete:

| Probe | Shape | Keyed rows | Miss |
|---|---|---|---|
| `ps_macro_twice`, `probe/pm1`, `pm2` | the dependent type written twice through a macro | 0 | none |
| `probe/tw1` | the same type written twice in the partial's arguments, **no macro** | 0 | none |
| `probe/tw3` | once in the arguments, once in the body | 0 | none |
| `probe/tw2` | three occurrences | 1 | none |

The written-occurrence scope treats a repeated type as a guess and, under a key scope, drops it without noting anything. In every one of these the key's **root** is right (`root[1]=void_t<typename n::S::X>`, the resolved sugar is in the `Args` slot).

So:
- WP-153's ruled Form R (walk the roots; do not trust row completeness) is confirmed by evidence and stays the design. Stage a (PartialMatch) needs only what Kiln main has: stage 0/1 and roots.
- KR-B asks Kiln to make keyed rows honest anyway (a guess under a key scope marks the key `INCOMPLETE` or notes a miss keyed to the key's template; and the partial's argument list gets its own written scope so `tw1`/`tw3` produce rows). This is diagnostics and defence in depth for Form R, not its prerequisite.

### 3.3 What keying costs

`measure.out`, 142 lib/Support `.cpp` TUs, all parse, keys on against keys off, alternating order, min of 4:

- wall time −0.2% (noise). For scale: written-refs itself is +15% over no dump.
- live memory +0.50%; sum of peak RSS +1.15%.
- 42,500 `PartialMatch` keys (median 240 per TU, max 1,193); 1,928 keys carry rows; 2,993 keyed rows; 987 not-completed runs.
- subst table 10.9 MB in total (about 77 KB per TU); roots 1.4 MB.

Keying is free at this scale. Slip should turn keys on unconditionally at stage a and delete the `slip_kiln::check` refusal.

### 3.4 Set semantics of template-keyed rows (L-set)

Rows of an alias template's specialisations are keyed by the alias template, so the ledger compares the **set** of entities over all its specialisations. `swap/`: `template <class T> using R = decltype(f(mk<T>()))`, used as `R<n1::A>` and `R<n2::B>`; the image exchanges which namespace each argument's `f` lives in. clang compiles both; PROOF fires on post; Kiln's rows keyed `spec=R` have the same entity set `{n1::f, n2::f}` before and after (only the `adl-cls` column differs). I predict this verifies in Slip; I did not run Slip (the brief forbids its suites). Round 1 pins it as a test whichever way it falls: if it verifies, it is the named limit `spec-rows-set-semantics` with a tripwire; if `adl-cls` or another operand already rejects it, it is a plain regression test and the limit text is dropped.

It is closed properly by §18.14 stage 4 (Alias keys: one key per alias specialisation). KR-F.

## 4. Miss conservation (V2, MF1)

The rule, in one sentence: **every `SpecMiss` Kiln reports is owed, and a miss nobody paid is paid by `<order>`.**

Mechanics, all in `slip_digest` operands (`ledger.rs`, `operands.rs`):

1. `gaps` is built from **every** entry of `spec_misses()`, with no filter. The `!synthesized_guide` filter on the miss path is deleted. (It existed to keep guide-keyed misses off units that are never decided; the sweep makes that unnecessary. Mutant R3 mutates a line that no longer exists.)
2. `decide(u)` marks `gaps[u]` consumed when it reads it (today it reads it only when `part.is_none()`; whichever branch it takes, it either emits the cause on `u` or leaves the gap unconsumed).
3. `order()` emits `<order>::<operands>` with cause `kiln/spec-row-miss` for every gap not marked consumed, the same way unclaimed rows already become `operands/unclaimed-name`. The unconsumed set is computed once after all units are decided and stored, so `order_again` returns the identical answer.
4. Nothing else may remove an entry from `gaps`. An exemption for a Kiln miss that is known spurious (rows 94–98) is a ledger row that names the miss shape, and is implemented as an expected-indeterminate fixture, never as a filter in this path.

Attribution: `unit_of` may map a miss to a unit that exists and is decided (good diagnostics), or to anything else (swept). WP-4190's chain `spec -> instantiated_from -> guide pattern -> instantiated_from -> source constructor -> described_template` may be used to name the class in the **message** of the `<order>` cause. It must not be used to decide whether the miss counts. Any indeterminate unit already blocks the TU's observer, so precision here buys diagnostics only.

Mutants the fix round must kill: S1 "drop the sweep" (killed by the V2 test and r3a); S2 "mark consumed without emitting" (killed by `wp231_row78_alias_guide_and_spec_miss_fail_closed` and the four differ fixtures that kill M5); S3 "sweep computed per call, not stored" (killed by an `order` / `order_again` equality assertion in the V2 test).

## 5. Interim guards

### 5.1 G1: CTAD through an alias template (rows 5 and 6)

- **Predicate** (reads Kiln records only): the TU contains a `DeducedTemplateSpecialization` type whose template name resolves to a `TypeAliasTemplate`, at any placeholder site (variable, `new`, functional cast, NTTP, return). Union with: any implicit `CXXDeductionGuide` whose deduced template is an alias template (what `record_alias_guide_explicit_gaps` finds today). The union matters because the first form catches failed or unusual sites and the second catches whatever placeholder site I did not enumerate.
- **Answer**: `<order>::<operands>` indeterminate, cause `kiln/alias-ctad-deducibility`.
- **It replaces** `record_alias_guide_explicit_gaps` and cause `kiln/alias-guide-explicit-spec-rows`: delete both. `probe/ex1-4` show row 78's shape is only unrecorded in the alias case (`ex3`); the non-alias nested cases have rows.
- **No C++ re-derivation**: it does not look at whether the head "has dependent entries" (review b's suggested narrowing). That narrowing is what would need Slip-side reasoning about which entries the check substitutes; `ag4` (alias of alias) and `ag6` (RHS) show how easily it would be wrong. The guard is per use of the feature.
- **Control** `ag8` (`GA3<n::S>`, explicit arguments): no `DeducedTemplateSpecialization`, has a row, rejected by the row with its ordinary cause. The test asserts the cause is not G1's.
- **Ledger**: row 78 is rewritten (same number): defect = rows 5 and 6 above; repros = the seven files; Slip location = the one guard function; removal = the pin move that brings WP-4189, on which the seven tests must flip from "indeterminate, cause G1" to "mismatch by row" in the same change.
- **Cost on LLVM lib/Support: 0 TUs.** The compile database is `-std=c++17`; alias CTAD is C++20 and Kiln does not form these types in C++17 mode. On libc++/libstdc++ headers in C++20 mode: an alias template is used for CTAD only where user code does so; the library headers do not. Cost is expected to be 0 there too; the implementer confirms with one lib/Support run and one `<vector>`+`<memory_resource>` (`std::pmr::vector v{...}` is the realistic user shape, and fails closed until WP-4189).

### 5.2 G2 (optional, coordinator's call): NTTP whose type is instantiation-dependent and not dependent

- The only K7 position that regresses against main. Predicate: a `NonTypeTemplateParm` whose written type has Kiln's `TypeFlags::INSTANTIATION_DEPENDENT` set and `DEPENDENT` clear. Answer: `<order>` indeterminate, cause `kiln/instantiation-dependent-nttp-type`. New ledger row; removal at the pin move with KR-D.
- It reads one Kiln flag and derives nothing. The implementer must first confirm Kiln sets `INSTANTIATION_DEPENDENT` on `void_t<typename T::X> *` at that position (the bug may be that the flag is lost; if it is, there is no guard to write and this item is dropped, not emulated).
- **My recommendation: do not build it.** Wait for KR-D, pin the shapes as expected-failing tests with a ledger row. Reasons: the shape does not occur in the target codebases; the other 9 K7 positions verify on main already and a guard for them would have to recognise `noexcept`/`explicit` operands by walking expressions (fix-up infrastructure); and Kiln resumes today. Build G2 only if KR-D cannot be scheduled this week.

### 5.3 The guard that is rejected: "matched partial with dependent argument entries"

Review b offered this for V3. Measured: 133 of 142 TUs commit a `PartialMatch` key and 130 commit one with rows. The guard fails 92% of lib/Support closed, against 123 mismatches today. V3 has verified on main since before WP-231; it is a named limit until WP-153 stage a, which is the next package, not a distant one.

### 5.4 Cost summary

| Guard | lib/Support TUs hit | Removal |
|---|---|---|
| G1 alias CTAD | 0 of 142 (C++17) | pin move with WP-4189 |
| Miss sweep (§4) | 0 new: the census finds 114 misses in 26 TUs, all K4 shape (`ErrorOr.h:79/83/210`, `APFloat.h:831/835`, `Error.h:511/660`), 0 guide-keyed, all already attributed | permanent (not a workaround) |
| G2 | 0 expected (no such shape by grep) | pin move with KR-D |
| Partial-match guard | 130 of 142: rejected | — |

After WP-4182 (K4) lands, the census predicts 0 spec-miss TUs on lib/Support.

## 6. K5 key

Answer to kiln-helper's question on WP-4189.

**Point 1** (complete `alias_deducible` so the missing-`X` forms are rejected as clang rejects them): **right as stated.** It must cover all five: alias default type argument, alias NTTP default, alias requires-clause, alias of alias, dependent right-hand side. Those are exactly the six Nope divergences in `nope-results.txt` minus K7's (`bg_alias_default`, `bg_ag1_requires`, `bg_ag2_nttp_default`, `bg_ag4_alias_of_alias`, `bg_ag6_rhs`); use `cxx/nope/bg_*.cpp` as the accept-invalid repros. This is the part that matters most: without it no key choice helps.

**Point 2** (rows from a successful check keyed to the formed guide specialisation, same key and `instantiated_from` chain as implicit guides): **right as stated**, with one addition. Slip already handles rows keyed to a synthesized-guide specialisation (they are claimed at `<order>` or by the class's unit; either way they are compared). The addition: where the source guide is **not a template** after the alias's arguments are applied (the path where `alias_guide` returns the guide after `alias_deducible` with no specialisation formed; `bg_alias_concrete_guide` is the shape), no guide specialisation exists. Those resolutions should be **rows keyed to the alias template**, not misses: the resolution is a function of (alias, source guide) alone, so one row per alias is exact, and a miss there would fail closed every TU that uses such an alias.

**Point 3** (a `SpecMiss` keyed to the owning alias template when synthesis resolves a name before any guide specialisation exists): **the alias template is the right key.** Reasons:
- It is a written declaration with a digest unit of its own, so the miss lands on a unit that is decided, and the cause names the declaration the user can look at. That is what V2's key (an implicit `FunctionTemplate` nobody wrote) lacked.
- No frame-side join is needed and none should be built. Under §4 a miss is safe under **any** key: consumed by its unit or swept to `<order>`. The key choice affects only where the cause is reported. Kiln should not spend design effort making the key "land in the right check".

Two requests on its shape:
- General rule for `SpecMiss.spec`, here and in KR-A: prefer the nearest **written** template declaration on the stack over a synthesized one. For implicit guides that would be the class template (WP-4190 documents the chain instead; either is fine for Slip after §4).
- Where the resolution does not depend on deduced arguments (as in point 2's addition), emit a row keyed to the alias template rather than the fallback miss. Keep the miss for what truly has no stable key.

## 7. Kiln requests

In priority order. Repro paths are under `docs/design/notes/231r-cxx/` (`measure/` holds the keying-cost script and output); kiln-helper cannot read Slip's repository, so the coordinator sends the files.

| Id | Request | Kind | Repros | Unblocks |
|---|---|---|---|---|
| **KR-D** (new, K7) | Substitute instantiation-dependent non-dependent constructs (CWG 1558) in: NTTP types (class, function, pack, variable, alias, member template, concept heads), `noexcept` operands (function, member), `explicit(...)` of a constructor template. Then rows follow from the ordinary path. Also the 2 reverse divergences (`alignas_member`, `base_arg`) as clang-compat. | conformance, **critical**: wrong images verify on Slip main | `k7/` (10 + 2), `dc_nttp_default`, `redecl_fn_head`, `redecl_noexcept`, and their `nope/` twins | row 13; removes G2 if built |
| **KR-C** (WP-4189, K5) | As §6: point 1 as stated (five shapes); point 2 as stated plus rows keyed to the alias template for the non-template-guide path; point 3's key as stated. Also covers `BuildingDeductionGuides` resolutions (row 78's `explicit`, `bg_alias_concrete_guide`). | conformance + record | `bg_alias_default`, `bg_ag1_requires`, `bg_ag2_nttp_default`, `bg_ag4_alias_of_alias`, `bg_ag6_rhs`, `bg_alias_concrete_guide`, `probe/ex3`, twins in `nope/` | rows 5, 6; removes G1 and ledger row 78 |
| **KR-A** (new) | The general invariant of §3.1 at the `written_row_keys` `None` arm: row, keyed row, miss, or documented exemption. `PartialSpecDeduction` exempt while keys are off. `SpecMiss.spec` prefers a written declaration. Kiln spec §18.9.1 "Completeness" restated as this invariant, with the exemption list closed. | record contract (design part: the exemption list) | Any C1 case: `bg_alias_concrete_guide`, `probe/ex3` | future frames fail closed by construction |
| **KR-B** (new, K8) | Under a key scope, a guess or missing pattern node must not commit a silently incomplete key: mark the key `INCOMPLETE` or note a miss keyed to the key's template. Give a partial specialisation's argument list its own written-occurrence scope so a type written twice gets its rows. | record | `ps_macro_twice`, `probe/tw1`, `tw3`, `pm1`, `pm2` (and `tw2` as the control that works) | defence in depth for WP-153 Form R; honest keyed dumps |
| **KR-E** (WP-4190, K6) | Beyond the doc: rows instead of a miss for an implicit guide's default template arguments and `explicit`. | reach, low: 0 hits on lib/Support | `bg_gic2`, `bg_implicit_default` | row 8 becomes a row |
| **KR-F** | Schedule §18.14 stages 2–4 (Satisfaction, DefaultArg, Alias keys). Stage 4 closes L-set. | record, planned work | `swap/` | row 10; WP-153 stages b–d |
| K4 (WP-4182) | In flight. Confirm the placement-new-in-class-template-member shape (review b N1) is covered. | — | `.build/review-231/b/k4/` | all 26 remaining miss TUs on lib/Support |

To kiln-helper also: both suites should carry a Nope twin for every template-head position they test (the K7 sweep script `k7sweep.py` is a ready generator). The twin is the only test that sees class C2.

## 8. Spec text for `spec/digest.md` (SF1)

Replace the WP-231 paragraph at the head ("An entry with zero rows in `specs_of(entry)` (and no `spec_misses()` hit) means nothing in this translation unit substituted it") with:

> **Coverage of substituted head entities.** The entities a template head resolves to after substitution are operands through Kiln's written-reference records, frame by frame:
>
> 1. *Instantiation* (including the nested frames that default-argument checking and template-template argument matching open): one `specs()` row per substituted written name. Each row is an operand of the unit that owns its key, or of `<order>` when no unit claims it.
> 2. *A substitution Kiln could not record* is reported as a `SpecMiss`. Every miss is consumed: by the unit its key maps to, as `kiln/spec-row-miss`, or else by `<order>` with the same cause. No miss is filtered.
> 3. *Class template argument deduction through an alias template* is not recorded. A translation unit that performs it is indeterminate at `<order>` with cause `kiln/alias-ctad-deducibility` (ledger row 78).
> 4. *A failed substitution* has no row. It contributes only its outcome, which is an operand of the unit that observed it (the chosen overload, partial specialisation or specialisation).
> 5. *A redeclared head* contributes the rows of its first declaration; redeclarations are bound to it by the redeclaration operand.
>
> Zero rows for an entry therefore means "no instantiation frame substituted it", not "nothing substituted it". The cases not covered are named limits:
>
> - `partial-match-outcome-only`: the binding of a partial specialisation's arguments during matching is read only as its outcome (which partial was chosen). An image that changes an entity named in a matched partial's argument list while the same partial still matches verifies. Closed by the `substitution` unit (§2.3, WP-153 stage a).
> - `spec-rows-set-semantics`: rows keyed by a template are compared as a set over its specialisations. An image that permutes which specialisation resolves to which entity, leaving the set equal, verifies. Closed by per-specialisation alias keys.
>
> **Trust boundary.** These records prove that every substitution Kiln performed is compared. They do not prove that Kiln performed every substitution the language requires; that is Kiln's conformance, held by differential tests against a reference compiler on each head position (the "Nope twin": the probed member replaced by an undeclared one must be rejected by both).

If the swap test turns out rejected (§3.4), the second limit is omitted. If G2 is built, add item 3b with its cause. Add both causes to the cause table; remove `kiln/alias-guide-explicit-spec-rows`.

WP-231's handback text gets the same correction (one paragraph pointing here).

## 9. Bug classes and the probes that close each

| Class | Statement | Instances | Variant probes (each lands as a permanent test) |
|---|---|---|---|
| **C1** | Kiln substitutes in a frame with no key and drops the resolution | review a V1 (TTP default), row 78, `bg_alias_concrete_guide` | For each frame kind in Kiln's `written_spec_key` match: one fixture where a name resolves inside it. Assert row, miss or named cause. Re-run when Kiln adds a frame kind (KR-A makes this automatic) |
| **C2** | Kiln never substitutes | V1 (five shapes), K7 (ten positions) | The **Nope twin** of every head-coverage fixture: expected "frontend rejects". And the position sweep (`k7sweep.py`): one construct across every head position |
| **C3** | Kiln notes a miss; Slip drops it | V2, R3 | Miss keyed to: a decided unit; an undecided unit; a synthesized decl; a decl of another file. All four must surface. Mutants S1–S3 |
| **C4** | The record exists in a table Slip does not read, or the table is silently incomplete | V3, `tw1`/`tw3`/`pm1`/`pm2` | **Twice-written**: every fixture's probed type written 2 and 3 times, with and without a macro. **Keys on/off** dump diff per fixture |
| **C5** | The spec claims more than the record guarantees | SF1 | Every "means nothing substituted"-style sentence in a WP or spec must cite the Kiln paragraph that says so; reviewers grep for "zero rows", "nothing substituted", "every substitution" |
| **L-set** | A template-keyed set hides a permutation | `swap/` | The swap pair for each template-keyed record kind (alias rows; later any key that merges specialisations) |

The process finding behind two rounds of wrong answers: both rounds tested the positions someone thought of. The sweep generators (`cases.py`, `k7sweep.py`) test a construct across positions and a position across constructs; round 1 lands them as the fixture generator so a new head kind or frame kind adds a row and a column, not a guess.

## 10. Fix round 1 contract

Bug classes named for the brief: C3 (items 1–2), C1/C2 guard (item 3), C2 pins (item 4), C4/L-set pins (items 5–6), C5 (item 7). Not in scope: reading keys (WP-153 stage a, a separate package started in parallel), any Slip-side substitution, any narrowing of G1 by head contents. Every test is a permanent non-`zz` test. Each fixture has images A and B and the clang-19 proof file named.

1. **Miss conservation.** Implement §4 points 1–4. Delete the `synthesized_guide` filter on the miss path.
   - `v2_implicit_guide_miss_swept` (`bg_gic2`): not Verified; `<order>` carries `kiln/spec-row-miss`; `order() == order_again()`.
   - `mf1_r3a_macro_explicit` (`r3a_macro_explicit`): `<order>` or the class unit carries `kiln/spec-row-miss`; not Verified.
   - `miss_keyed_to_decided_unit` (`probe/pm3`): cause on the unit, **not** duplicated on `<order>`.
   - `g_implicit_guide_ctor_default` (`bg_implicit_default`): row and miss both present; not Verified.
   - Existing: `wp231_row78_alias_guide_and_spec_miss_fail_closed` (cause name updated in item 3), the four differ fixtures that kill M5.
   - Mutants S1, S2, S3 killed; report which test kills each.
2. **Miss census unchanged.** One LLVM lib/Support run before and after item 1: the set of (TU, miss) pairs surfaced must be a superset of before, and the verified count must not drop for a reason other than a newly surfaced miss (expected: no change, 0 guide-keyed misses). Report the numbers.
3. **Guard G1.** Implement §5.1; delete `record_alias_guide_explicit_gaps` and cause `kiln/alias-guide-explicit-spec-rows`; rewrite ledger row 78.
   - Not Verified, `<order>` cause `kiln/alias-ctad-deducibility`: `g_alias_guide_alias_default` (`bg_alias_default`), `ag1` (`bg_ag1_requires`), `ag2` (`bg_ag2_nttp_default`), `ag4` (`bg_ag4_alias_of_alias`), `ag6` (`bg_ag6_rhs`), `alias_concrete_guide` (`bg_alias_concrete_guide`), `row78_alias_explicit` (`probe/ex3`, replaces `indeterminate/_/wp218-r78-alias`).
   - Control `ag8` (`inst_alias_explicit_ag8`): Mismatch by row, cause is not G1's.
   - Controls that must stay decided by rows, without G1's cause: `bg_member_guide_outer`, `bg_nested_implicit_outer`, `probe/ex1`, `ex2`, `ex4`.
   - Site variants for the predicate (own probes, listed in the handback): alias CTAD in `new`, in a functional cast, as an NTTP type, as a return type, at namespace scope and in a function template; in C++17 mode the predicate never fires.
   - Mutant "drop G1" killed by the seven tests; mutant "G1 only on guide decls" and "G1 only on placeholder types" each killed by at least one site variant, or the handback says which half is provably redundant and it is removed.
4. **K7 pins.** No guard (unless the coordinator orders G2). Ledger row (new number) for K7 with KR-D as removal. Fixtures `dc_nttp_default`, `redecl_noexcept`, `redecl_fn_head` and three more from `k7/` (`nttp_type_alias`, `noexcept_member`, `explicit_ctor_tmpl`) land as **expected-wrong pins**: the test asserts today's verdict and names the ledger row, and fails loudly when Kiln's fix flips it. Their raw-spelling controls (`dc_nttp_default_raw`, `redecl_fn_head_raw`, `probe/ne5`) assert Mismatch by row.
5. **V3 pins.** `p_partial_spec_args` (`ps_class`), `p_var_partial_spec_args` (`ps_var`), `c2` (`ps_member`), `c3` (`ps_in_fn`), plus `ps_macro`, `ps_twice` (`probe/tw1`): expected-wrong pins naming limit `partial-match-outcome-only` and WP-153 stage a. WP-153 stage a's acceptance is that all six flip to not Verified; `tw1` is the one that proves it reads roots and not rows.
   - This is the one place this contract leaves a known wrong image verifying. It is on main today, it is named in the spec, and the closing package is launched with this round. The coordinator reports it to the operator in those words.
6. **Swap pin.** `swap/pre.cpp` → `post.cpp` as a fixture. If Verified: expected-wrong pin naming `spec-rows-set-semantics` and KR-F. If rejected: a plain regression test, and the limit is struck from item 7's text.
7. **Spec.** `spec/digest.md` per §8; `docs/wp/WP-231.md` handback corrected; ledger rows 78 (rewritten) and K7 (new); cause table updated.
8. **Nope twins.** For every fixture in items 1, 3, 4, 5: a twin fixture asserting the front end's verdict on the Nope form (reject, or accept for the partial-match cases where SFINAE falls to the primary). The eight twins that diverge from clang today are pinned as expected-wrong with their Kiln request (KR-C or KR-D). These need no digest run; they are `slip_kiln` front-end tests.
9. **Handback** lists: own variant probes per class (§9), mutants and killers, the lib/Support before/after table, and any shape where the implementer found G1's predicate needed Slip to reason about C++ (which stops the item and comes back here; it is not patched).

Parallel, not part of round 1: **WP-153 stage a** (keys on, `substitution` units for `PartialMatch`, Form R). Its brief cites §3.2–3.3 here: roots not rows, keys on unconditionally, delete the `slip_kiln::check` refusal, measure against the numbers in §3.3.

Order of pin moves afterwards: WP-4182 (K4) → expect lib/Support misses 0. WP-4189 → remove G1, flip seven tests. KR-D → flip the K7 pins. Each is a WP-233-style package whose diff is the pin, the ledger row removal and the flipped expectations.
