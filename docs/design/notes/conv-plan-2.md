# LLVM convergence plan, revision 2 (Fable, 2026-12-05 07:55 ET)

Supersedes `.build/fable-conv74e/conv-plan.md`. Based on the WP-295 diagnosis
(`.build/impl-295/stay-diagnosis.md`) and on six measured runs of
`cargo xtask corpus migrate llvm --from llvm --to mason -j 6` on lib/Support
(151 units), made on a throwaway worktree at `775a374c1` with measurement-only
patches (kept as `.build/fable-conv2/measurement-patches.diff`; data in
`.build/fable-conv2/r1` .. `r6`). Worktree, target dir and kept stores are
removed; no repository was edited.

## 0. What was measured

All runs carry the WP-295 `subst_failed` fix. "KR20 sim" keeps a `used` key only
when it is virtual or Kiln's `DeclFlags::USED` is set. "FT cut" disables the
name-wide friend tie.

| run | setting | rounds, stop | stay set r1 | pins r1 | pins final | movers left | outcome |
|---|---|---|---|---|---|---|---|
| diag-cf (impl-295) | `subst_failed` only | 4, `max_rounds` | 59 | 858 | 2,290 | - | 0 / 139 / 12 |
| r1 | + KR20 sim + FT cut | 6, `pin_none` | 14 (S2 12, S1g 2) | 560 | 2,302 | 416 of 2,826 | 0 / 139 / 12 |
| r2 | r1, H-F-only pins dropped | 4, `pin_none` | 14 | 360 | 574 | 2,080 of 2,826 | 0 / 139 / 12 |
| r3-r6 | r1 + cause logs | 1 / 6 | 14 | 560 | - | - | same |

(outcome = verified / refused / unchanged; `wrong` 0 everywhere.)

Round-1 refused sites in r1 (1,618): `spell_rejected` 1,474, `macro_body` 60,
`route_unseen` 37, `contested` 26, `crossing` 12, `stay_not_honoured` 4 roots
(247 pins), `tag_declares` 4, `divergent` 1.

Four facts decide the plan.

**F1. The edit set is a cliff, and a 94-site floor holds it at 0.** A set with
any blocking refusal is never applied, so `verified` is 0 until the last
refusal is gone. Every run ends `pin_none` on the same 94 sites in 9 files,
whose found units and holders are all already pinned: `macro_body` 53
(ARMAttributeParser.cpp `ATTRIBUTE_HANDLER` 42, CommandLine.cpp `PRINT_OPT_DIFF`
11), `route_unseen` 37 (SlowDynamicAPInt.cpp 27, CachePruning.cpp 4,
TarWriter.cpp 3, type_traits.h 2, Optional.cpp 1), `crossing` 3, `spell_rejected`
1. No stay-set work can move `verified` while these stand.

**F2. Pins cannot clear the macro floor: they flip the edit, they do not remove
it.** r6 logged P0's proposal at the floor sites. In round 1 it is
`Spell{M}` (demanded `[M]`); once holder and found unit are pinned it becomes
`Spell{S}` (demanded `[S]`): P0 still wants `::llvm::X` at a name that is found
through the file's `using namespace llvm;` and whose meaning did not change.
The site is in a macro body, so neither edit can be written. This is the
unimplemented U1 (design 09 §7): P0 computes with the directive as written and
no after-image decision for it. The same cause produces the volume: 110 of 151
units have a file-scope `using namespace llvm;`; round 1 emits 10,136 `spell_m`
edits (2,552 more dropped) against 12,226 reroots, and 1,398 of the 1,474
`spell_rejected` sites, 55 of 60 `macro_body`, 35 of 37 `route_unseen` and all
12 `crossing` sites are in .cpp files at names reached through directives. The
earlier plan gave U1 to WP-245; WP-245 is DU-1 (directive paths,
`directive_keep`), not the directive edit. No package owns U1.

**F3. `spell_rejected` is two causes, both about records, neither about the
stay set** (r4/r5, 4,111 logged rejections):
- 62% (2,551): `admit_moved` (`requalify/spell.rs`) asks Kiln whether
  `mason::<child>::...` names the moved view, with a counterfactual
  `new_ns = [mason]`, `rehome_ns = [(child, mason)]`. Kiln answers
  `NotPlainText(child)` (2,067) or `MacroStateDiffers` (484): its PP1 check
  treats a re-home as a cut and paste and demands that every opening of the
  child namespace be one plain file-text run. No text moves here (the root is
  renamed or wrapped in place), so the check is asked the wrong question. Every
  rung-3 spelling into a nested moved namespace (`yaml`, `vfs`, `sys::fs`,
  `detail`, `cl`) is refused; root-level spellings pass. Top files:
  VirtualFileSystem.cpp 388, YAMLParser.cpp 317, YAMLTraits.cpp 198.
- 38% (1,560): `anchor_piece` finds neither `found` nor `entity` on the anchor
  row (`role: Expr`, `how: None`): a name with no single found declaration
  (dependent or overload-set name) for which P0 nevertheless proposed a spell
  from route declarations.

**F4. H-F cascades, and the cascade, not the stay set, eats the movers.** With a
14-key stay set, H-F starts at 4 roots (Demangle.h, Chrono.h, CommandLine.h,
FileSystem.h; 247 pins) and then runs 88 / 27 / 8 / 1 / 0 roots as each
round's pins make further roots Mixed; 416 of 2,826 movers survive (15%). With
H-F-only pins dropped (r2) the per-use pins alone converge at 574, the stay set
at 800 (S4 46, S7 166) and 74% of movers survive, but 113 roots are then Mixed.
Per-use pins make roots Mixed; wraps only convert that into kept movers.

## 1. Where the earlier model went wrong

The failed assumption: **that the refusal classes were secondary effects of a
falsely large stay set, so shrinking the stay set would let units verify one
by one.** Three measurements contradict it. (a) Outcomes are not incremental:
the edit set is all-or-nothing, so `verified` is a cliff, and a floor of 94
unpinnable sites holds it at 0 whatever the stay set is (F1). (b) The dominant
refusals do not come from stayers at all: they come from names reached through
file-scope `using namespace` directives, which P0 respells one by one because
U1 does not exist, and from two record gaps in spelling (F2, F3); with the stay
set at its true 14, round 1 still refuses 1,618 sites. (c) H-F pins per root
and has gain above 1, so even 4 seed roots cascade to 124 (F4). A process error
compounded it: the plan generalised one reduced repro (D-B) to 141 seeds
without a per-arm census of the corpus; the census showed the incomplete arm
and the use scan were different defects. And U1 was attributed to WP-245, which
never contained it.

## 2. The pin budget

- **Keep the stop in the product, make it a measure in the harness.**
  `slip migrate` keeps `--max-pins` and the 2% default: for a user, a migration
  that pins a quarter of the root is a failed migration and must say so. The
  corpus harness runs with the stop disabled and records the number. While
  wraps are unwired and U1 is missing the budget cannot be met (560 pins in
  round 1 against 57 with a perfect stay set); stopping there only hides the
  later rounds.
- **Do not count an H-F opening as one pin.** That would report 4 where 247
  units stop moving. The quantity that matters is loss:
  `movers_round1 - movers_final`, which includes the S4/S7 closure of the pins.
  The budget is 2% of that. Record the split beside it: per-use pins, H-F-only
  pins, H-F roots per round. The split shows what W1 buys; the total shows what
  the user loses.
- **`max_rounds` versus `pin_none` does not change the verified line and does
  change the diagnosis.** Both mean "nothing applied". But `max_rounds = 4` hid
  the floor: every run that is allowed to finish ends `pin_none` in round 4 to
  6 on the same 94 sites. The harness runs to a fixed point (`max_rounds` 8)
  and treats `max_rounds` as an unfinished measurement, not a result. A history
  line records: stop, rounds, round-1 sites by reason, **floor sites by reason**
  (sites refused in the last round with pin none), movers round 1 and final,
  the pin split, stay set by seed.
- **`wrong = 0` is vacuous today.** Nothing has ever been applied, so the judge
  has never compared verify with clang on a migrated image. Reports must say
  "0 of 0 judged" until the first applied image. This is the reason to
  front-load the floor.

## 3. The revised order

The curve has two regimes. Before the cliff, the plotted quantity is **floor
sites** (94 now) and **round-1 refused sites** (1,618); `verified` stays 0.
After the cliff, it is verified / verify_rejected / clang_rejected and
**movers retained**. Packages are ordered by what removes the cliff first, then
by movers retained.

### Step 0, now, all in parallel

- **WP-295 lands** with `subst_failed`, plus the harness fields of §2 (floor
  sites, per-reason site counts, pin split, movers final, `max_rounds` 8) and
  per-site lines in the pin dump (the measurement patch shows the shape).
  Expected point: 0 / 139 / 12, stay set 59, round-1 pins about 858, stop
  `pin_none`, floor 94.
- **WP-291, the Kiln pin move.** Independent. Expected: no change in outcomes.
  Kiln main changed the paste-epoch code (`keeps_position_site`,
  `exact_paste_epoch`), so re-run the F3 census after it: the 484
  `MacroStateDiffers` rejections may fall; the `NotPlainText` ones will not.
  It also brings batch53 macro partial rows (WP-4456) and written-scope lookup
  (WP-4435), which the `crossing` tail needs.
- **FT1, friend ties from `friend_binding`** (answer to the coordinator's
  input). `Ast::friend_binding`, `FriendBinding` and `FriendView::binding` are
  **already in Slip's pin `07530ba1e`** (`friend_form.rs` and `friend_view.rs`
  are identical at the pin and at `078acaf9b`; only spec text differs). No Kiln
  wait. Design:
  - Replace the `FriendKind::Undeclared` scan and `functions_by_name` in
    `relocate/mod.rs` `friend_ties` by a walk over every `DeclKind::Friend` row
    (pattern and instantiated) of classes under `--from`.
  - `introduces = false`: tie the class's unit to unit(`bound`) only.
  - `introduces = true`: the friend is a new hidden entity; tie to the
    non-friend namespace-scope redeclarations in `Ast::redecls_of(bound)`, and
    to nothing when there are none.
  - Pattern row, non-dependent signature: the row's `bound` is final; use it.
  - Pattern row, dependent signature (`bound = None`): no tie from that row;
    the instance rows in each TU carry it, and the fold already unions ties
    across observers (closed world over the build, as KR20). No instances, no
    tie.
  - Non-dependent row with `bound = None`: fail closed (`unit_unknown`), never
    a name-wide guess. Rule `Qualified`: no tie; it is an ordinary reference.
  - No name-wide over-approximation in any arm. `FriendView::binding(friend,
    as_if)` is not used yet; it is W3's question.
  - Removes ledger row 10. Merge with WP-244b (its "finality" blocker is
    answered by this rule).
  - Review must probe the unsound direction: drop a tie that is needed and show
    verify rejects the image (note the digest tables mark `friend_bindings`
    `Decision::Out`; if verify cannot see a broken friend, that is a finding).
    Kiln BACKLOG WP-281 (a deferred friend template never matched against a
    later namespace redeclaration) makes `redecls_of(bound)` incomplete: probe
    it; a hit is a Kiln defect and a stop, not a Slip workaround.
  - Expected: no round-1 change. Later rounds: S7 339 / 357 / 358 becomes
    67 / 160 / 171. Stay set 59 unchanged in round 1 once `subst_failed` is in
    (the 294 -> 101 cut was measured before it).
- **W1 chain continues** (WP-297, 298, 299, then 300, 301). See step 2.

### Step 1: remove the floor (the first judged image)

Three packages in parallel; the cliff needs all three.

- **U1, the directive decision (new package; the largest lever).** Depends on
  WP-245 (directive paths). Design:
  - A file-scope or namespace-scope `using namespace <path>` in an owned file,
    whose path resolves into `--from`, gets a fold-level decision readable by
    P0: `keep`, `retarget` (rewrite the root components to `--to`) or `pair`
    (keep and add the image directive after it).
  - `retarget` when every entity the build reaches through it moves; `keep`
    when every one stays; `pair` otherwise. The decision is a union over
    observers at the fold, like every other shared-header claim.
  - P0 then walks W(name, S) and W(name, M) with the after-image directive set
    as a fact. A name found through the directive before and after is `keep`.
    A spell is proposed only where the paired view is really ambiguous (a
    nested namespace present in both roots).
  - The directive edit is a structural edit of the directive's
    nested-name-specifier, from Kiln's `udir_path` record. Its text is never
    scanned by Slip.
  - **Null-move invariant, as a permanent test:** a name whose found
    declarations and holder all stay, reached only through directives that are
    `keep`, gets no claim. F2 is its regression: ARMAttributeParser.cpp and
    CommandLine.cpp with everything pinned must produce zero sites.
  - A directive inside a macro body or a non-owned file is `keep`, with P0
    falling back to today's per-use behaviour for the names it reaches.
  - Expected: `spell_m` about 10,000 -> under 1,500; round-1 refused sites
    1,618 -> 150 to 300; per-use pins 360 -> under 100; floor `macro_body`
    53 -> 0.
- **T-unseen, the `route_unseen` floor (37 sites, 4 causes; small package plus
  Kiln requests, §4).** `route_incomplete` 28: out-of-namespace definitions
  with a qualified operator declarator-id (`detail::operator+=`,
  `llvm::operator<<`), whose found row has no name and no route.
  `placement` 7: CachePruning.cpp `seconds(0)`, `system_clock`; TarWriter.cpp
  `OpenFlags`, `CreationDisposition`, `openFileForWrite`. `specifier` 2:
  type_traits.h `decltype(...)::value`, a class-scope member lookup that needs
  no edit. Each is a missing or unread Kiln fact; none is to be patched by a
  Slip-side walk.
- **T-cross, the 3 `crossing` and 1 `spell_rejected` floor sites**
  (`offsetof(DynamicAPInt, ...)` twice, `LLVM_LIKELY(Pos != StringRef::npos)`,
  DataExtractor.cpp `sys::swapByteOrder`). After WP-291: macro-argument sites
  read from batch53 partial rows. U1 probably removes the need for an edit at
  all four; measure after U1 before spending on them.

Expected point after step 1: stop `refusal_free`; the first applied image.
Without W1 the H-F cascade still runs, so only 15 to 30% of movers move, but
every unit is judged. Guess: verified 70 to 120 of 151, the rest
verify_rejected or clang_rejected with real defects to work, `wrong` measured
for the first time. This is the first real run; nothing else should be
scheduled ahead of it.

### Step 2: keep the movers (W1 and what feeds H-F)

- **W1 plain wrap (WP-300 after 297/298/299).** Do H-F's whole-opening pins
  disappear with W1? **For plain roots, yes; H-F itself does not.** Non-plain
  roots keep the same refusal and the same RootMovers pin set. The 4 round-1
  roots look plain, so 247 pins -> 0 and the 88-root second round does not
  start from them. But r2 shows that per-use pins alone make 113 roots Mixed,
  and many of those will not be plain. So W1's yield depends on step 1: after
  U1 the per-use pins are few and the Mixed roots are few. Order: U1 before
  W1's measurement, though both are built in parallel.
  Expected after step 1 + W1: movers retained 15-30% -> 85% or more; loss
  within reach of the 2% budget only after KR20.
- **KR20 consumption (waits for Kiln WP-4516/4517).** Drop the use scan; read
  the USED contract. Expected: stay set 59 -> 14 (S2 12 genuine, S1g 2),
  round-1 pins 858 -> 560 before U1, H-F seed roots 11 -> 4.
- **KR22, in-place re-home (new Kiln request, §4), then the Slip change in
  `admit_moved`.** Removes 62% of `spell_rejected`. After U1 the remaining
  demand is header spellings into nested namespaces (76 of the 1,474 sites are
  outside .cpp files), so this is smaller than its raw count; it is still a
  wrong question put to Kiln and is fixed there.

### Step 3: tails, by floor contribution after each run

`anchor_piece` on rows without a found declaration (F3, 38%); `contested`
(26; VirtualFileSystem.h 24); `tag_declares` 4; header `macro_body`
(YAMLTraits.h 4, BitmaskEnum.h 1; design 10); `divergent` (Hashing.h);
G-1 `symbol_mentions` (ledger row 44); KR-5 spelling (ledger rows 110-112);
W2, W3.

### Parallelism

Step 0's four items are independent. Step 1's three are independent of each
other and of W1; U1 needs WP-245 first. FT1, KR20 consumption and KR22 touch
`relocate/mod.rs`, `defined.rs` and `requalify/spell.rs` respectively: no
overlap. U1 and T-unseen both touch the P0 walk: one implementer, or U1 first.
Run convergence after every merge; each run now gives floor, sites and loss,
so every package has a visible number before the cliff.

## 4. Kiln records

| record | on Kiln main? | design part |
|---|---|---|
| `DeclArena::subst_failed` | yes, in pin | none; read it (WP-295) |
| `friend_binding`, `FriendBinding`, `FriendView::binding` (KR21) | yes, in pin | none at Kiln; the Slip rule is FT1 above. Check Kiln WP-281 (later namespace redeclaration of a deferred friend template) |
| `udir_path`, `udir_path_status` | yes, in pin | none; U1 writes its edit from it. Needed in addition: whether the directive is plain tier-0 text of an owned file (existing site record) |
| `function_pattern`, `NamespaceDef`, `placement_admissible`, `fn_emission`, `vtable_emission` | yes, in pin | none (W1 chain) |
| macro partial rows (WP-4456), written-scope lookup (WP-4435) | main only | none; arrive with WP-291 |
| **KR20** USED as a contract (WP-4516/4517) | no | settled in the request: USED means odr-used per [basic.def.odr], false for unevaluated operands and constant reads, closed-world union across the build |
| **KR22** in-place re-home (new) | no | **Design:** the question "what does this path name once namespace N is a member of P instead" must be askable for a namespace whose tokens do not move. Either a flag per `rehome_ns` entry (`in_place`), or a separate `rename_ns: (root, new path)` entry that models renaming or wrapping the root. For such an entry PP1 (`check_plain_runs`, paste-epoch checks) does not apply, because macro state at every token is unchanged by construction; layout-name checks (`check_layout_names`) still apply. Prefer `rename_ns`: it states what Slip does and lets Kiln derive the children. Repro: `resolve_ns_path` with `new_ns=[mason]`, `rehome_ns=[(llvm::yaml, New(0))]` on any TU where a `yaml` opening contains a macro expansion returns `NotPlainText` |
| **KR-spec** qualified names that need no route (new, three parts) | no | (a) a written ref whose qualifier is a `decltype`-specifier or other type-valued specifier: mark the lookup as class-scope member lookup of that type, so Slip classifies it Member/keep; (b) a qualified operator (or conversion) declarator-id: give the row the declaration it redeclares and the namespace path its qualifier names, like an identifier declarator-id; (c) the `placement` cause on `seconds(0)`, `OpenFlags`: say which declaration and directive step the route went through. Slip has no answer for any of these today and must not derive one |
| found set for a row with no single `found` (F3, 38%) | no | **Design:** for a dependent or overload-set name, the written ref carries the set of declarations name lookup found at the template definition (phase 1), with the name symbol. Slip's `anchor_piece` then has a name and can prove the image names the same set. Check Kiln main first: `how: None` may already have a companion record |
| `Ast::symbol_mentions` (G-1) | no | as requested (ledger row 44) |
| KR-5 view spelling | no | as requested (ledger rows 110-112); lower priority after U1 |
| K-P, K-E, K-G (194r, W3) | no | as in `194r-plain-wrap.md` |

Priority for kiln-helper: KR20, KR22, KR-spec (b) and (c), found-set, KR-spec
(a), G-1, KR-5.

## 5. Stops (send the plan back to Fable)

- **Any step:** `wrong > 0`. Stop everything; this outranks the order.
- **Step 0, WP-295:** stay set outside 50-70, or the run ends on a floor other
  than the 94 sites above (a different floor means these measurements do not
  describe main).
- **Step 0, FT1:** the unsound-direction probe passes verify (a dropped needed
  tie is accepted); or S7 after the final round is above 250; or a WP-281 shape
  is hit in the corpus.
- **Step 0, WP-291:** any outcome flips, or round-1 sites move by more than
  10% in either direction without a Kiln WP that explains it.
- **Step 1, U1:** `spell_m` above 3,000, or round-1 refused sites above 500, or
  `macro_body` floor not 0 with ARMAttributeParser.cpp and CommandLine.cpp
  still on it. Each means the cause in F2 is not the whole cause. Also stop if
  the design needs Slip to read directive text or to re-derive what a directive
  reaches: that is a Kiln record, ask for it.
- **Step 1, as a whole:** floor not 0 after U1, T-unseen and T-cross; or the
  stop is `refusal_free` and fewer than 40 units verify; or more than 30 are
  `clang_rejected` (then verify, not the planner, is the next subject).
- **Step 2, W1:** fewer than 3 of the 4 seed roots are plain; or movers
  retained after step 1 + W1 is under 60%; or H-F roots in round 2 exceed 20.
- **Step 2, KR20:** stay set above 20 after consumption.
- **Step 2, KR22:** nested-namespace spellings still refused for a cause other
  than layout names.
- **Standing triggers** (CLAUDE.md): a WA two rounds running, a reopened
  class, a WA in Slip code that emulates C++, or 4 fix rounds without MERGE,
  on any of these packages.
