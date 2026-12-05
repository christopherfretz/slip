# 194r: the plain wrap (design revisit of WP-194 after six fix rounds)

Status: design, taken as the design for WP-194's replacement (operator rule (d)).
Inputs: `docs/wp/WP-194.md` on `origin/wp/194-fr6` (head `624f011ed`), reviews
first and b to f, the convergence plan (`conv-plan.md`, step 3), main `9aa5b0699`
(Kiln pin `07530ba1e`), Kiln main `7b78a6365`.
Probes and their output are in the sibling directory `194r-probes/`
(`194r-probes/zz_fable194r.rs.txt`, `194r-probes/probe1.out`; run on FR6's Kiln pin `d3d1d6964`,
every case parsed with 0 errors).

Paths below are relative to the Slip repository unless they start with `kiln/`.

## 0. Decisions in one screen

1. WP-194 does not converge because of one design flaw: **an open-ended positive
   arm**. It tries to produce a wrap for every shape of design 09 §5, and each
   shape is decided by Slip-side reasoning (bytes, macro windows, first-opening
   order) from one observer's parse at map time, with its own refusal reason and
   its own pin set. Every review found the next shape.
2. The replacement is **W1, the plain wrap**: one closed positive arm whose
   premises are all Kiln records, and one refusal (`stay_not_honoured`) with one
   pin set computed from the basis. Nothing is copied from the source; the two
   halves of a wrap are synthesized. Everything that is not plain refuses and
   stays, exactly as on main today.
3. **Kiln has the records already, in both pins**: `NamespaceDef`
   (`inline_kw`, `has_attrs`, `not_spelled`, brace locations) and
   `placement_admissible`. No Kiln request blocks W1. Four ledger rows retire.
4. **FR6 is replaced, not reviewed.** Its sound parts (segments, RA, H-M, the
   placement wiring, the test drivers, every fixture) are carried onto current
   main; its emulations (class D windows, first-opening rule, header copying,
   byte readers, kind 40) are deleted.
5. Six packages: T0 (characterize), K37 (opening door), IN1 (inline no-split),
   W1 (the wrap), W2 (M4 omission), W3 (narrowing on census demand).

## 1. Root causes

Finding classes of the earlier revisit: V (verify accepts a wrong image), P1
(plan accepted, verify or clang rejects), P2 (a refusal that does not cure), P3
(over-refusal). WA below is the reviews' own word (a wrong image left the
planner); through re-check e no review ran `slip verify`, f did and found no V.

| RC | Root cause | Findings | Why rounds reopened it |
|---|---|---|---|
| RC1 | **A header is reproduced by copying or respelling source text at a new point.** A copy means what its source meant only if the macro and directive state is the same at the copy point. | F4 (attributes dropped), F5 (directives repeated), WB5, MF-B2 (q4d), WA-C1 (d1, d1b, d2, d7), SF-C2, SF-C3, SF-D1, SF-D2, SF-D3, N-C1, N-E3 (e13), `header_bytes_plain`, ledger rows 102 and 103 | Each round added one more window check (`header_macros_change`, `window_events`, `header_idents`). The set of ways a token sequence changes meaning between two points is the preprocessor. |
| RC2 | **Inline namespaces: Slip emulates [namespace.def]/3 (first opening decides inline) over the post-image, with "written inline" unknown.** | F1, F6, WB4 (q3g), MF-B1 (q3d), WA-C2 (f1, f1c, f7), MF-C1 (h1 to h3), N-D1 (HA1), WA-E1 (i1f, i1g), SF-E3, P2-2 (q3f), P3 V25/q3e | The first-opening rule needs the order of openings across every file and observer, and a reader for `inline`. Slip had neither; `lex_starts` and `MAX_UNKNOWN_INLINE` are the residue. Kiln's `NamespaceDef::inline_kw` answers the reader half and was not used. |
| RC3 | **A global decision is taken from one observer's map.** Runs, keep-whole, pins and `pin none` were computed per TU. | F2, F3, WB2 (q3a), WB3 (q3b), SF-C1 (k4), MF-D1 (q4g, q4d2), SF-D4, MF-E1 (E6, E9, E12), SF-E2 (w2a, w2b), N-E2 (ME7), P2-1 (p1ra, p1rb, p1rc), part of MF-C1 | Each refusal site has its own pin rule; a round fixed the sites the review hit. FR6 lists more than ten pin-producing functions in `wrap.rs`. |
| RC4 | **Macro-written openings and owned-macro wraps, with more than one writer predicate.** | F1, WB1 (q2b, q2b3), N-B1 (q4j), F4, mutants M9 and N3, B1/B2/B5, a6 | "Is this opening one we can rewrite" was answered separately by blocks, wraps and the header writer. |
| RC5 | **One byte range, several readings** (a file included twice under different macro state, `#embed`, the same header as text and as data). | WA-E1 (i1h), a6, P1-1 (q2f, q2g), R1 to R3 survivors | `MultiRead` was a Slip-side detector; each new way to read a file was a new case. |
| RC6 | **Second readers.** Byte scanners decide trivia, token starts and directive lines. | re-check e FU table, f FU, N-C1, WA-C2 | Fold: `compute_stayer_runs`/`is_only_ws_and_comments` (on main too). FR6 `wrap.rs`: `run_boundary_tokens`, `first_token_hi`, `next_line_after_directive`, `only_ws_between`, `opening_body_bounds`; `opening.rs`: `lex_slice`, `header_has_directive`. |
| RC7 | **Scope creep into the 08 §4.9 `reopen` routine contract.** | F7, SF-B3 | The shared routine was specified for general callers before one caller worked. |

The three examples the brief offers map as follows: "text ranges instead of
semantic membership" is RC1 + RC6; "the stay set and the pin loop" is RC3;
"emulating lookup or hiding" is RC2 (it is the namespace-definition rule, not
lookup, that is emulated) and RC1 (the preprocessor).

**The one flaw.** RC1, RC2, RC4 and RC5 are the same thing seen from four
sides: the positive arm has no closed premise. "This wrap is right" was argued
shape by shape from Slip's own reading. RC3 is the matching flaw on the negative
side: no single place decides "refuse, and here is what cures it".

## 2. Design

### 2.1 The rule

> A wrap is emitted only when every premise below is a Kiln record that says
> yes. Any other answer, including "unknown" and a record gap, is one refusal:
> `stay_not_honoured` on the root opening, pinning the root's subtree movers
> taken from the basis.

This is how main behaves today for every mixed root (`Wraps::Unwired`); W1 only
adds the positive arm. So W1 cannot make a currently refused root worse, and a
refusal is always the one main already has, whose cure (the movers stay, the
root is no longer renamed) is already exercised by the pin loop.

### 2.2 Plain opening (premise P-open)

For an observer, an opening `d` is **plain** when `Ast::namespace_def(d)`
(`kiln/crates/kiln_ast`, spec `kiln/spec/ast.md` §19.4) exists and:

- `inline_kw == None`, and the namespace entity is not inline
  (`decls.namespace(d).is_inline() == false`);
- `!has_attrs` (covers kept, ignored and dropped attributes: probes
  `d15-dropped-attr`, `q4d-vis-macro`, `gnu-attr`);
- `!not_spelled` (covers macro-written header tokens, `_Pragma`, an empty
  macro, a directive between header tokens, a macro as the name: probes
  `f7-inl-macro`, `ha1-empty-inline`, `macro-open`, `pragma-in-head`,
  `name-macro`, `directive-in-head`);
- `name` is present (not anonymous);
- `namespace_kw`, `lbrace` and `rbrace` are file locations (`!is_macro()`),
  `rbrace` is `Some`, and all are in one inclusion instance of one file;
- `parent` is a namespace or the translation unit (not `LinkageSpec`, not
  `Export`; probe `nested`).

A **plain chain** is a root opening under `--from` plus every opening between it
and a run's innermost opening, all plain. For a nested-name opening
(`namespace a::b::c {`, `component_count == 3`) every component record must be
plain; the components share one brace.

A comment, newlines, a digraph brace or a line splice in the header do not make
it non-plain (probes `comment`, `digraph`, `splice-ucn`): W1 never copies the
header, so its spelling does not matter.

The door: `slip_kiln::openings::plain_opening(unit, decl) -> Result<PlainOpening,
NotPlain>` with `NotPlain` one of `Inline`, `Attrs`, `NotSpelled`, `Anonymous`,
`MacroBrace`, `Split`, `Parent`, `NoRecord`. This is the only writer predicate
(closes "two writer predicates"). `openings::written_inline` becomes a read of
`Ast::written_inline` and stops returning `Unknown("kiln/written-inline")`.

### 2.3 Runs (decided at the fold, from rows only)

A **run** is a maximal sequence of consecutive member rows of one opening, in
one file, that are all stayer units, with between them and at their ends:

- no mover row, no nested-opening row;
- no barrier row of kind `Include`, `MacroExpansion`, `Unrecognised`,
  `SkippedGroup` or `ForeignOpening` (`slip_model::migrate::BarrierKind`).
  Such a row ends the run; it is never inside one.
- `Directive` barrier rows may lie inside a run (a `#define` between two
  stayers); conditional balance is certified at map (2.5, P-cond).

Rows are the basis' member rows (every observer's facts joined). The fold
reads **no file bytes**: `compute_stayer_runs` loses its `file_bytes` parameter
and `is_only_ws_and_comments` is deleted from `crates/slip_reduce/src/fold.rs`
(it is a second reader on main today, behind the `Wired` branch). Two adjacent
stayers are one run because no row lies between them, not because the bytes
between them are blank.

H-F is literal again: every stayer unit of a renamed root is covered by a run,
or the root refuses `stay_not_honoured` with pins = the root's subtree movers.
FR6's "Wired over-stay ruling" (`refused_spans_all` counted as covered) is
reverted. A stayer that sits inside a barrier (a macro invocation, an included
file's text, a linkage block) is covered by no run, so its root refuses; that
is the W1 behaviour for those shapes and needs no code of its own.

The fold publishes runs in the basis (the existing kind for wrap runs; `lo` and
`hi` are the first row's `lo` and the last row's `hi`, which are Kiln's
`decl_extents.full` offsets as recorded by `members.rs`). Kind 40
(`NsWrapMeta`) is not needed and is not carried over. Kind 41 (`RootMovers`)
stays: it is the pin set.

### 2.4 The edit

For a run in innermost opening `o` with plain chain `c_0 (root) … c_n = o`,
written with brace openings `b_0 … b_k` (a nested-name opening is one brace):

- leading half, inserted at `run.lo`:
  `}`×(k+1) then, for each brace opening outermost first,
  ` namespace <names> {` with the root component spelled `<from>`;
- trailing half, inserted at `run.hi`: the same with the root component
  spelled `<to>`.

`<names>` are the AST names of the components joined by `::` (the identifier,
not the source spelling; probe `splice-ucn`). Each half is on its own line(s);
layout is fixed by `spec/migrate.md` and not derived from the source. The
segments (`RootSegments`) are the tiling of the root body by run boundaries;
requalification reads segments, as in FR6.

W1 has **no M4 omission**: a run at the very start or end of an opening still
gets both halves, which can leave an empty `namespace acme { }`. That image is
correct, only untidy; W2 removes it with a row rule at the fold.

W1 does not move comments: a doc comment directly above the first stayer of a
run stays above the leading half. Cosmetic; request K-G below would let the
half go above it.

### 2.5 The certificate (per observer, at map)

For each basis run whose file this observer reads, `plan_wraps` checks, in
order, and stops at the first failure:

- **P-open**: the chain is plain (2.2).
- **P-name**: `openings::macro_clear` holds for `namespace`, every chain name,
  the `--from` root component and the `--to` root component. (Membership in
  `PpRecord::defs()` over the whole unit; `Unknown` on a record gap is a
  failure. Wider than needed; see K-E.)
- **P-place**: `unit.placement_admissible(file, run.lo)` and `(file, run.hi)`
  are both `Ok`, and both return `opening == o`. Any `Err` is a failure
  (`MultipleInstances`, `OutsideIncludeGuard`, `SkippedGroup`,
  `InsideMacroInvocation`, `InsideDirective`, `InsideComment`,
  `NotMemberBoundary`, `InsideLinkageOrExport`, `OpeningSpansFiles`,
  `UnknownText`, `NoRecord`, `NotEditable`, `NotInUnit`).
- **P-cond**: every conditional directive of `PpRecord::conds_in(run span)`
  has its whole chain (opener to `#endif`) inside the span. (A Kiln record, not
  a reader. The two pastes are then in the same conditional group.)
- **P-row**: the observer's own members of `o` inside `[run.lo, run.hi)` are
  all stayers per the basis, and the observer sees no member the basis lacks
  (H-M over `RootSegments`; a failure here is a map **error**, not a refusal,
  as in FR6).

An observer that does not read the file emits nothing for the run. An observer
for which the run is in a skipped group fails P-place (`SkippedGroup`) and
refuses in W1; W3 narrows this with K-P.

### 2.6 The one refusal

There is exactly one refusal emitter in the wrap path:

```
refuse_wrap(root, cause) =
    refuse(stay_not_honoured) at root's anchor,
    pins = basis RootMovers(root)      // kind 41, every observer
    note = cause                       // not_plain:<NotPlain>, macro_name:<ident>,
                                       // placement:<PlacementReason>, cond_imbalance
```

- The pin set is a function of the basis and the root only. It cannot differ
  between observers.
- It is non-empty: a root with a stayer and no mover is not renamed at all
  (D-skip at the fold), so it never reaches the wrap path. An empty set here is
  a map error (`wrap_pins_empty`), never `pin none`.
- RA (root atomicity) as in FR6: a refusing root withholds its rename, its
  insertions and its segments in that observer.
- Reasons 32 to 39 of 09 §5.3 (`mixed_expansion`, `conditional_split`,
  `inline_reopening`, `inline_mismatch`, `include_split`, `linkage_block`,
  class D `directive`, `not_plain`) are no longer emitted by wraps. They
  survive as cause notes. The census of cause notes on the corpus decides which
  arm W3 adds.

Cross-observer: if one observer certifies a run and another refuses the root,
reduce must report the refusal and apply nothing for that root (refuse beats
replace on the same anchor). T0 pins this with a test; if reduce does not
behave so, that is a stop (section 5).

### 2.7 Inline namespaces

Wraps: an inline opening is not plain, so no run lies in one or under one, and
no half ever names one. A wrap therefore puts no inline namespace's content
into an S segment. All first-opening machinery in FR6's `wrap.rs`
(`inline_culprits`, `first_opening_culprits`, `opening_landing`,
`moverless_opening_pins`, `MAX_UNKNOWN_INLINE`) is deleted, not ported.

What remains is a property of the block rename, not of wraps, and exists on
main without wraps: when some roots holding openings of an inline entity `v`
under `--from` are renamed and others stay, `v` is split into `legacy::v` and
`acme::v`, and each side's first opening decides whether that side is inline.

- **IN-1 (package IN1)**: per inline entity under `--from` (entity inline, or
  any opening with `inline_kw`), if the basis has its openings' roots on both
  sides (some renamed, some staying), every renamed root holding one refuses
  `stay_not_honoured` with pins = basis root movers of those roots, cause
  `inline_split`. Decided at the fold from opening rows plus a new row bit
  `inline_kw` (from `NamespaceDef`), so it is one decision for all observers.
  This is a sufficient condition: no inline entity is ever split, so
  [namespace.def]/3 is never re-evaluated on a new order.
- Main's root-level `InlineUnknown` (29) disappears (the record is never
  unknown); `InlineMismatch` (27) is subsumed by IN-1 for split entities and
  kept for the unsplit case it was written for.
- The exact rule (allow a split when each side's first opening has `inline_kw`
  consistent with the entity) is **IN-2**, deferred until a corpus needs it
  (libc++ `inline namespace __1` is opened by macro and refuses on `not_spelled`
  anyway).

### 2.8 Closure argument per class

- **RC1 (copying).** No source byte is copied. The halves consist of `}`, `{`,
  `namespace`, `::` and identifiers from the AST. Punctuators cannot be macros.
  Each identifier is certified not a macro name anywhere in the unit (P-name).
  The original header is certified to mean exactly `namespace <names> {` with
  no attribute, no `inline` and nothing else between its tokens (P-open:
  `has_attrs`, `inline_kw`, `not_spelled` are Kiln's statements about what the
  parser consumed, including dropped attributes and empty macros). So the
  synthesized header declares the same namespace with the same properties,
  whatever the macro state at the paste point. F4, F5, WB5, MF-B2, WA-C1 and
  the SF-D class have no code path left.
- **RC2 (inline).** Wraps: inline openings are outside the positive arm
  (P-open). Rename: IN-1 forbids every split, so the first opening of each
  resulting namespace is the first opening of the original. `inline_kw` is
  Kiln's: f1 (`#define FI inline` on the line before) reads `inline_kw=false`,
  f7 reads true with `not_spelled`, HA1 (`#define inline`) reads false with
  `not_spelled` (probe output). Proof side: the digest carries `flags-inline`
  (`crates/slip_digest/src/decl_scope.rs`), so verify rejects an image where
  inline-ness changed; test `verify_rejects_inline_flip` confirms this, and if
  it fails that is a V finding against verify, raised before W1 lands.
- **RC3 (one observer).** Runs come from the basis (2.3). The refusal has one
  emitter and its pins are `RootMovers(root)` from the basis (2.6). There is no
  `pin none`. So two observers cannot disagree on runs or pins, and a refusal
  cures in one round: once the root's movers stay, the root is all stayers and
  is not renamed. P2-1's three-round cure and every `pin none` dead end are
  unreachable by construction.
- **RC4 (macro openings, predicates).** One predicate, `plain_opening`, in
  `slip_kiln::openings`, used by wraps and by blocks' own opening checks. A
  macro-written opening is `not_spelled` or has macro brace locations and
  refuses. Owned-macro wraps (09 §9.3) are out of scope.
- **RC5 (several readings).** `placement_admissible` answers
  `MultipleInstances` for a file read twice and `OutsideIncludeGuard` for text
  outside the guard (probe `pl-twice-unguarded`). Reading a file as data
  (`#embed`) is main's `ReadingFact` (K2/K3), which refuses the file's edits at
  the fold; FR6 already deleted `MultiRead`.
- **RC6 (second readers).** Offsets are Kiln extents; boundaries are certified
  by `placement_admissible`; headers are not parsed by Slip. Every byte scanner
  listed in RC6 is deleted, the fold's included. A reviewer greps for them
  (test `no_byte_readers_in_wrap_path`, section 6).
- **RC7 (routine).** No shared `reopen` routine in this unit. The 08 §4.9
  contract stays with API-E8 and takes `plain_opening` and the synthesized
  halves as its base when it is built.

What W1 does not claim: that every name inside a run still resolves the same
once the run sits in `legacy` and its neighbours in `acme` (a
using-directive that moved, a sibling that moved). That is requalification's
job over segments, and verify's to prove. A wrap image that verify or clang
rejects is P1 against requalify; it counts toward the stops.

## 3. Kiln requests

Checked against Kiln main `7b78a6365` and both pins.

**Nothing blocks W1.** Already present, at `d3d1d6964` and `07530ba1e`:

- `NamespaceDef`, `Ast::namespace_def`, `Ast::namespace_defs`,
  `Ast::written_inline` (Kiln WP-3850/WP-3875, `kiln/spec/ast.md` §19.4);
- `placement_admissible` (Kiln WP-4046/4063/4223), re-exported as
  `slip_kiln::openings::placement_admissible` / `Unit::placement_admissible`;
- `PpRecord::defs`, `conds_in`, `instances_of`, `gaps`.

Ledger `docs/requests/kiln-workarounds.md`: rows 37 and 38 (written-inline
unknown) and rows 102 and 103 (K6a header bytes) retire with K37 and W1.

Requests, none urgent, in priority order:

| Id | Record | Design part (Kiln's to design) | Needed by |
|---|---|---|---|
| K-P | A pair query: `placement_pair(file, lo, hi) -> Result<PlacementPair, Reason>` certifying both offsets are member boundaries of the same opening, in the same inclusion instance and the same conditional group, active or skipped, with every conditional between them closed inside. | The definition of "same group" for a skipped region (Kiln has a private `paste_cond_at`); whether a skipped pair can be certified at all without parsing the skipped text. | W3 (stayers under `#if`); replaces P-cond and the `SkippedGroup` refusal. |
| K-E | Macro state at a location: `is_macro_at(name, loc)` (defined, undefined, unknown), from the definition/undef history. | Liveness across inclusion instances. | W3; narrows P-name from "anywhere in the unit" to "at the paste". |
| K-G | The leading-trivia record of a declaration: the offset where its attached comment block starts. | Which comments attach (Kiln's doc-comment rule). | W2, cosmetic: the leading half goes above a doc comment. |
| K-D | Defect: `#include "x"` followed by `#import "x"` (re-check f, q2e). Reproduction in `.build/review-194/f/` probes. | none | no package; report in the next batch. |

The exact instrument on Kiln main (`kiln_driver::exact_path`, re-parse of the
edited unit with a certified `DeclMap`) is not requested here: it is built for
moved declarations and qualifier edits, and W1's argument does not need a
re-parse. If W3 or IN-2 wants positive arms whose premise cannot be stated on
records, the request is "extend the exact path to namespace-header edits", and
that is a design return, not a fix round.

## 4. FR6 disposition

**Replace.** Do not review or land `624f011ed`.

Reasons: it is 355 commits and 641 files behind main (last merge `565e26c09`),
on an older Kiln pin; it still holds the class D window emulation
(`FileCondMap::header_macros_change`, `window_events`, `header_idents`,
`class_d_refuses`), the first-opening rule, header copying (`OpeningWriter`,
`header_bytes_plain`), kind 40 and five byte readers; and its written-inline is
still `Unknown`. A review would be a seventh round on the same flaw.

PR #98 is closed with a comment naming this note. `refs/archive/wp-194-fr6`
keeps the head.

### 4.1 Carried over (re-applied on current main, not merged)

| From FR6 | To | Change |
|---|---|---|
| `MigrateClaimBuilder::segments` / `RootSegments`, `requalify/world.rs` reading segments | W1 | as is |
| RA via `PendingRootRename` | W1 | as is |
| H-M assertion | W1 | as is; failure is a map error |
| `check_placement_admissible`, `map_placement_reason` | W1 | every `Err` maps to the one refusal with a cause note |
| `Wraps::Unwired` deleted, `Wired` in production | W1 | as is |
| kind 41 `RootMovers` | W1 | as is (the pin set) |
| `#embed` through `ReadingFact`, `MultiRead` deleted | already on main or W1 | check main first |
| `tests/common/wraps_driver.rs` (`cure_loop`, `clang_check`) | T0 | plus a `verify_check` step |
| every fixture of `relocate_wraps.rs`, `_fr1.rs` … `_fr6.rs`, `relocate_cost.rs` | T0 then W1 | re-blessed by class, 4.2 |

### 4.2 Not carried

`wrap.rs` beyond `plan_wraps`' skeleton (class D, inline culprits, M4 at map,
moverless-opening pins, all byte readers), `opening.rs`, `wrap_meta.rs`
(kind 40), the fold's `refused_spans_all` extension, "empty moverless roots
kept", FIXP1.

### 4.3 Findings to tests

Every fixture is re-blessed into exactly one of three expectations:

- **wrap**: exact post-image bytes, `clang_check` passes, `slip verify` accepts;
- **refuse-cure**: round 1 refuses `stay_not_honoured` with the stated cause
  note and non-empty pins, round 2 plans, `clang_check` and verify pass;
- **rename-owner**: the shape has no wrap in it; the test pins main's
  behaviour and, if that is a wrong image, is filed against the rename owner
  (WP-193/195 line) with the test marked as the reproduction.

| Finding | Expectation under W1 | Test (file `crates/slip_refactor/tests/relocate_wraps_plain.rs` unless stated) |
|---|---|---|
| F1 | refuse-cure, `not_plain:not_spelled` or `inline` | `f1_inline_by_ro_macro_refuses` |
| F2, WB2 (q3a) | wrap; two observers with different member sets produce byte-equal claims | `runs_from_basis_two_observers` |
| F3, WB3 (q3b), SF-C1 (k4), SF-D4, SF-E2 (w2a, w2b), P2-2 (q3f, fr4 none-user) | refuse-cure in one round, or wrap; never empty pins | `no_pin_none_*` (one per probe) |
| F4, MF-B2 (q4d) | refuse-cure, `not_plain:attrs` | `attrs_opening_refuses`, `vis_macro_opening_refuses` |
| F5, WB5 | refuse-cure, `not_plain:not_spelled` | `directive_in_header_refuses`, `macro_in_header_refuses` |
| F6, WB4 (q3g), MF-B1 (q3d), V25/q3e | IN-1 refuse-cure, or wrap outside the inline opening | `crates/slip_refactor/tests/relocate_inline_split.rs`: `in1_*` |
| F7, SF-B3 | out of scope: the 08 §4.9 routine belongs to API-E8; W1 has no routine | none; recorded in `docs/wp/` for API-E8 |
| WB1 (q2b, q2b3) | refuse-cure, `not_plain:not_spelled` | `ro_macro_expanding_owned_macro_refuses` |
| N-B1 (q4j) | rename-owner | `crates/slip_refactor/tests/relocate_refusals.rs`: `owned_nsname_macro_used_elsewhere` |
| WA-C1 (d1, d1b, d2, d7) | wrap when P-name holds, refuse-cure `macro_name:<id>` otherwise; clang passes either way | `c1_d1`, `c1_d1b`, `c1_d2`, `c1_d7` |
| WA-C2 (f1, f1c, f7), N-D1 (HA1) | f1, f1c: IN-1 or wrap per `inline_kw=false`; f7, HA1: `not_spelled` | `c2_f1`, `c2_f1c`, `c2_f7`, `ha1_empty_inline` plus `crates/slip_kiln/tests/openings.rs`: `inline_kw_*` |
| MF-C1 (h1 to h3) | D-skip: root not renamed, no planner abort | `moverless_mixed_root_h1` … `h3` |
| SF-C2, SF-E3 | record gap fails P-open or P-name: refuse-cure | `record_gap_refuses` |
| SF-C3, SF-D1 to D3, N-C1 | code deleted; shapes kept as wrap or refuse-cure | `sf_d1`, `sf_d2`, `sf_d3` |
| N-C2 | out of scope: K1 is defence in depth with no reachable shape (review c) | none |
| MF-D1 (q4g, q4d2), MF-E1 (E6, E9, E12), P2-1 (p1ra, p1rb, p1rc), N-E2 (ME7) | refuse-cure in exactly one round; pins equal across observers | `one_round_cure_*` |
| N-D2 | barrier now read by the fold's run rule | `crates/slip_reduce/tests/fold_runs.rs`: `barrier_ends_run` |
| N-D3 | out of scope here: a flaky `relocate_blocks` test; report to its owner if it still reproduces on main | none |
| WA-E1 (i1f, i1g, i1h) | i1f, i1g: IN-1; i1h: `placement:MultipleInstances` | `e1_i1f`, `e1_i1g`, `e1_i1h` |
| N-E3 (e13 digraph) | wrap (synthesized halves use `{ }`) | `digraph_opening_wraps` |
| P1-1 (q2f, q2g `#embed`) | refused at the fold by `ReadingFact` | `embed_read_refuses_q2f`, `_q2g` |
| R1 to R3 survivors | code deleted | mutants of section 6 replace them |
| q2e | Kiln defect K-D | Kiln's test |
| k1a to k1e (tiling) | wrap | `tiling_k1a` … `k1e` |
| SF-B1, SF-B2 | SF-B2: shard sections coexist in order | `crates/slip_reduce/tests/fold_runs.rs`: `sections_coexist` |
| libc++ (`macro_body`, `overlapping_members`) | unchanged; all refuse upstream of wraps | corpus census |

Any FR1 to FR6 fixture not named here is still re-blessed into one of the three
expectations; none is dropped. T0's handback lists fixture → expectation.

## 5. Plan and stops

In order. "Trusted" = trusted base: independent review before merge.

| # | Package | Size | Trusted | Content |
|---|---|---|---|---|
| 1 | **T0 characterize** | M | no | On current main (wraps unwired): port `wraps_driver.rs` with a verify step; land every FR1 to FR6 fixture and every review probe as a permanent test with main's present outcome (all mixed roots refuse and cure). Rename-owner shapes (N-B1, WB1's rename half, i1h, embed) land as tests or as findings. Adds `refuse_beats_replace_same_root` at reduce and `verify_rejects_inline_flip`. No product code. |
| 2 | **K37 opening door** | S | yes | `slip_kiln::openings::plain_opening`; `written_inline` reads Kiln; delete `Unknown("kiln/written-inline")`, `Tokens::lex_starts` uses for openings; reason 29 unreachable and removed; retire ledger rows 37, 38. Kiln-level tests from `docs/design/notes/194r-probes/zz_fable194r.rs.txt` land as `crates/slip_kiln/tests/openings.rs`. |
| 3 | **IN1 inline no-split** | S | yes | Opening rows gain `inline_kw`; fold rule IN-1; tests `relocate_inline_split.rs`. Can run in parallel with W1 after K37. |
| 4 | **W1 plain wrap** | L | yes, two reviews | Fold: byte-free runs, literal H-F, runs in the basis. Map: `plan_wraps` = certificate 2.5 + synthesized halves + one emitter; segments, RA, H-M, `Wired`. Spec: `spec/migrate.md` wraps section rewritten to 2.2 to 2.6; design 09 §5.3 reasons become cause notes. Re-bless T0's fixtures. Retire ledger rows 102, 103. |
| 5 | **W2 M4 omission** | S | yes | Fold marks a run "first" or "last" in its opening by rows (no row before or after it in the opening); the map then omits the empty half-block. Needs the opening to be plain to its brace (already P-open). Optional K-G. |
| 6 | **W3 narrowing** | S each | yes | Only on the cause-note census after the first corpus run with W1: stayers under `#if` (K-P), P-name narrowed (K-E), `Include` or `MacroExpansion` members inside a run, IN-2. One arm per package, each with its own closure argument in its WP. |

T0 and K37 can start at once and in parallel; W1 starts when both are merged.

**Stops (back to design, no further fix round):**

1. Any wrong image (WA or V) out of W1's positive arm. The arm is closed; a WA
   means a premise is false, which is a Kiln record defect (fix at Kiln) or a
   hole in this argument. Not a new guard.
2. A wrap refusal that does not cure in one round, or an empty pin set.
3. A fix that adds a byte or token reader, a new refusal reason, or a per-shape
   pin rule in the wrap path.
4. `verify_rejects_inline_flip` fails (verify accepts an inline-ness change):
   stop IN1 and W1, raise as V against verify.
5. Reduce applies a certified run for a root another observer refused.
6. Wrap images rejected by verify or clang (P1) in 2 consecutive W1 review
   rounds: the fault is in requalification over segments; revisit that, not
   wraps.
7. W1's corpus run moves fewer than 3 of the five named headers out of
   `stay_not_honoured`: read the cause notes before any W3 package.

**Expected effect on the LLVM curve** (`cargo xtask corpus migrate`, lib/Support,
now 0 verified / 140 refused / 11 other, per the convergence plan): after
WP-295 leaves under 10 mixed root openings, W1 should remove
`stay_not_honoured` for the plain ones among Demangle.h, CommandLine.h,
FileSystem.h, Chrono.h and WindowsError.h. The convergence plan's estimate of
+10 to +30 verified units for step 3 stands, with the lower half likely for W1
alone: a stayer under `#if` (WindowsError.h, parts of FileSystem.h) or
declared through a macro refuses until W3. `wrong` stays 0; IN1 and K37 move
nothing on LLVM by themselves. The cause-note histogram is reported with the
curve.

## 6. Tests

Files (new unless noted):

- `crates/slip_kiln/tests/openings.rs`: `plain_*` and `inline_kw_*`, one per
  case of `194r-probes/zz_fable194r.rs.txt` (`inline-ext`, `f1-define-fi`,
  `f7-inl-macro`, `ha1-empty-inline`, `d15-dropped-attr`, `q4d-vis-macro`,
  `gnu-attr`, `comment`, `digraph`, `macro-open`, `pragma-in-head`,
  `name-macro`, `directive-in-head`, `nested`, `splice-ucn`), asserting the
  `plain_opening` answer; `placement_*` for `pl-basic`, `pl-twice-unguarded`,
  `pl-linkage`, `pl-macro-member`.
- `crates/slip_reduce/tests/fold_runs.rs`: `adjacent_stayers_one_run`,
  `mover_ends_run`, `nested_opening_ends_run`, `barrier_ends_run` (one per
  `BarrierKind` except `Directive`), `directive_inside_run`,
  `stayer_in_barrier_refuses_root`, `runs_independent_of_file_bytes` (same rows,
  different bytes between them, same runs), `hf_literal_cover`,
  `sections_coexist`, `in1_split_refuses_both_sides_pins_from_basis`.
- `crates/slip_refactor/tests/relocate_wraps_plain.rs`: the table of 4.3, plus
  `wrap_basic_exact_bytes`, `wrap_nested_chain`, `wrap_nested_name_opening`,
  `wrap_two_runs_one_opening`, `wrap_define_inside_run`,
  `wrap_trailing_comment_and_block_comment` (offsets from probe `pl-basic`),
  `cond_imbalance_refuses`, `skipped_group_observer_refuses`,
  `macro_named_namespace_refuses`, `macro_named_to_component_refuses`,
  `linkage_parent_refuses`, `anonymous_chain_refuses`,
  `wrap_pins_equal_across_observers`, `refuse_beats_replace_same_root`,
  `verify_rejects_inline_flip`, `no_byte_readers_in_wrap_path` (a source test:
  `wrap.rs` and the fold's run code contain no `file_bytes`, `as_bytes`,
  `lex_slice` or `lex_starts`).
- `crates/slip_refactor/tests/relocate_inline_split.rs`: `in1_*`.
- Existing `relocate_wraps*.rs`, `relocate_cost.rs`: kept, re-blessed (T0, W1).

Every wrap test runs `clang_check` and `slip verify` on its post-image; every
refuse-cure test asserts the cause note, the pin set, and a plan in round 2.

Mutants that must die (each applied alone):

| # | Mutant | Killed by |
|---|---|---|
| M1 | `plain_opening` ignores `has_attrs` | `attrs_opening_refuses` |
| M2 | ignores `not_spelled` | `directive_in_header_refuses`, `ha1_empty_inline` |
| M3 | ignores `inline_kw` | `c2_f7`, `in1_*` |
| M4 | ignores entity inline (non-inline extension of an inline namespace) | `plain_inline_ext` |
| M5 | accepts `LinkageSpec` parent | `linkage_parent_refuses` |
| M6 | checks only the innermost opening, not the chain | `wrap_nested_chain` variant with a non-plain outer |
| M7 | P-name skips the `--to` component | `macro_named_to_component_refuses` |
| M8 | P-name skips chain names | `c1_d1` |
| M9 | P-place checks only `run.lo` | `cond_imbalance_refuses`, `e1_i1h` |
| M10 | P-place does not compare `opening == o` | `wrap_nested_chain` |
| M11 | P-cond removed | `cond_imbalance_refuses` |
| M12 | refusal pins from this observer's movers | `wrap_pins_equal_across_observers`, `one_round_cure_*` |
| M13 | refusal emitted with empty pins instead of the map error | `no_pin_none_*` |
| M14 | RA dropped (rename emitted for a refusing root) | `one_round_cure_*` (clang), `refuse_beats_replace_same_root` |
| M15 | fold: a barrier does not end a run | `barrier_ends_run` |
| M16 | fold: `Directive` ends a run | `directive_inside_run` |
| M17 | fold: H-F counts a refused span as covered | `stayer_in_barrier_refuses_root` |
| M18 | leading and trailing halves swap root components | `wrap_basic_exact_bytes` |
| M19 | `}` count off by one for a nested-name opening | `wrap_nested_name_opening` |
| M20 | IN-1 refuses only the first renamed root | `in1_split_refuses_both_sides_pins_from_basis` |
| M21 | H-M returns a refusal instead of an error | existing H-M test from FR6, carried |

Review brief for W1 (two independent reviews): attack the premises, not the
shapes. For each of P-open, P-name, P-place, P-cond, P-row: find a source where
the Kiln record says yes and the synthesized image means something else. Such a
source is a Kiln defect or stop 1. Also ask: CI cost head vs main per step and
per test binary; any second reader; any fix-up infrastructure.
