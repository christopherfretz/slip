# Flat edit sets: the record algebra

Design revisit of the unit "flat edit sets and image objects" (the spec's
milestone M4, `spec/edits.md` section 8.7), after four review rounds without a
merge verdict. Read at the unit head `1487e9a25`; the pass driver that consumes
the records is read at `9b727d9ec` (`crates/slip_cli/src/migrate_run/passes.rs`).
Nothing here was run. Line numbers are of those two commits.

## 0. Verdict

The byte algebra is settled (I4 holds in 200,000 wide trials with and without
insertions) and is not touched by this design.

The record algebra was never specified. The reading "two fixes will be followed
by a round-5 finding of the same family" is right, and the family is wider than
the two open findings show:

- There are not two pairs of routes but six entry routes to a flat set
  (section 2.1), and they differ in at least nine record kinds (section 6),
  among them the `changed` exemptions that `Declared` is built from and the
  piece tags that `Declared.tokens` is built from.
- The suggested fix for F14 (remove the early return of `carry_residue`) turns a
  silent difference into an abort: a flat set that holds a refusal without a
  residue row next to another pass's residue fails the model's own validator
  (`crates/slip_model/src/formats/editset.rs:1281`, "a refusal has no matching
  residue site"), and `flatten` returns that error (`flatten.rs:858`).

So the unit needs one stated model and a structure in which a route cannot
compute a record. Decisions, each argued below:

- **F13.** A pure deletion that lies strictly inside a copied segment is an
  origin of the destination. One predicate decides what a copy takes from the
  earlier flat set, the same for edits that wrote bytes and edits that wrote
  none. A deletion at a segment boundary is not taken. A deletion outside every
  copy is represented on its own row (it always has one).
- **F14.** A flat set holds the admitted refusals only: all refusals of a pass
  that has residue, none of a pass that has none. The early return is right in
  meaning; the defect is the other route (`settle_to_flat` keeps everything).
  The routes become one, so the answer cannot differ.
- **Structure.** One entry (`flatten`), a byte stage that computes no record, one
  record function over geometry, one table for set-level records, and a
  per-destination (not per-pass) choice of piece representation.

## 1. What the consumers need

| Consumer | Where | What it reads | What it needs from the model |
|---|---|---|---|
| Final-gate blame | `passes.rs:529-553` (`origins`) | the overlay span that holds a refuted point, then the flat edit whose `(path, lo, hi)` **equals** that span's pre range, then all its `origins`; failing that, every row whose `subjects` holds a rejected unit key | rows correspond one to one with overlay spans (else no hit); a row names every site its text depends on; subjects are the union over those sites |
| Step back and replay | `passes.rs:619-640` (`respond`), `:793-817` | steps back the hits of the **earliest** pass among them, truncates later frames, lists as dropped every origin of a later pass from live and cancelled rows | an origin that is named costs a deeper replay if it was not the cause; an origin that is missing removes the option to step back there. Every origin of every pass must be on a live or cancelled row |
| Pair attribution, guarded-pair fallback | `judge_pairs.rs:59-93` | rows with an insertion origin near the span; the fallback only when `origins.len() == 1` | a lone insertion's row has exactly one origin whatever else the pass holds (irrelevance); an insertion whose text is gone is not on a live row |
| Insertion counts (guard G1, wrap accounting, reports) | `crates/slip_model/src/editset.rs:646-660` | distinct insertion origins over live rows | same as above |
| `Declared` | `crates/slip_reduce/src/declared.rs:83-110` | `rules`, the `rule` of every entry of `subjects`, `changed` entries in force, dependent landings of the pieces | `changed` of every pass, the subject table of every pass, and the `Dependent` tags of pieces wherever their bytes land |
| Residue validator | `formats/editset.rs:1238-1283` | residue and all refusals | exact correspondence: every refusal site is a residue site and the reverse; no pins on them |

Two facts decide F13.

First, the driver steps back at the earliest pass among a row's origins. A
later pass moves a declaration whose body an earlier pass respelled by deleting
a qualifier. If the destination does not name the deletion, a refutation there
can only step back the move; the declaration stays behind. If it names the
deletion, the driver steps back the deletion and proposes the move again with
the qualifier kept. Under a completeness-first goal the second is the wanted
repair, and when the deletion was not the cause the price is one replay, after
which the move's own pass refutes it in the ordinary way.

Second, "delete `old::`" and "replace `old::foo` by `foo`" are two spellings of
one change. A rule that names the second at a copy destination (it wrote bytes)
and not the first makes the record depend on how an observer happened to cut its
edit. The predicate of section 3.3 treats both alike.

The reviewer's alternative ("a deletion writes no bytes, do not name it") is
coherent and cheaper to replay, but it hides the step-back above and keeps the
spelling dependence. It is rejected for those two reasons.

## 2. Structure

### 2.1 The routes at the head

| Route | Code | Shape of the result |
|---|---|---|
| a. `settle_to_flat`, no insertion | `flatten.rs:112-125` | the pass set cloned: nested edits, copies that carry, one row per edit, a carried child not named by its destination, every set-level record of the pass kept |
| b. `settle_to_flat`, insertions | `:127-169` | root edits only, every copy written out as literal bytes, rows from `absorb_node_provenance`, set-level records of the pass kept |
| c. `flatten(F, ES)`, no insertion ("slice") | `:226`, `:543-587`, `:1156-1253` | root edits, copies cut through `F`, rows merged in `expand_copies`, `slice_base_edit`, `emit_root_cluster`; set-level records are `F`'s, plus the pass's residue and refusals when it has residue |
| d. `flatten(F, ES)`, insertions ("materialized") | `:222-226`, `:621-684` | as b, then the earlier writers recovered afterwards by `include_settled_writers` |
| e. `flatten(F, G)` with `G` already flat | `:216-218`, `:709-717` | `G`'s rows taken as given |
| f. `flatten(B, ES)` with `B` not flat | `:207-212` | a, then c or d |

Which of c and d runs is decided by `(!next.insertions.edits.is_empty())` for the
whole pass (`:226`). The driver always enters by c or d with an empty base
(`passes.rs:132-135`); tests and the wide generator enter pass 1 by a or b
(`tests/flatten/wide.rs`, `check_stage`).

### 2.2 The structure that replaces them

1. **One entry.** `flatten(F, ES, pass, rungs)` is the only composition.
   `settle_to_flat(ES, pass)` is defined as `flatten(F0, ES, pass)`, where `F0`
   is the empty flat set of `ES`'s plan and transform (the constructor moves from
   `slip_cli` `migrate_run.rs:1703` into the model crate). Route f is that
   definition applied first. Route e is refused (`Invalid`) unless a caller is
   found; none was found outside tests.

2. **A normal form** (section 3.1), checked by the flat branch of the validator,
   so a flat set of shape a cannot be represented. `F` is then always root
   edits whose copies carry nothing, and `expand_copies` over the base is
   deleted.

3. **A byte stage that computes no record.** It is today's code with the record
   fields removed. For every output flat edit it returns the range, the pieces,
   and its **members**: the indices of the rows of `F` it absorbed and the root
   nodes of `ES` it absorbed. Members are produced in one place, the cluster
   walk `compose_file_roots`, which both representations already share.
   `TranslatedEs` loses `prov`, `observers`, `votes`, `first` and gains
   `members`.

4. **One record function**, in its own module (`records.rs`), the only code that
   builds an `EditProvenance` or sets `subjects`, `tiers`, `macro_site`,
   `notes`, `observers`, `votes`, `first` of a flat edit. Its inputs are
   geometry only: the rows of `F`, the root post spans of `F`
   (`build_root_post_spans`), the layout of the raw pass set
   (`layout_for_settle(ES)`: nodes, copies, carried edits, carried insertions),
   the rungs, and the members. It reads no bytes and no pieces. Section 3.3 is
   its definition.

5. **One table for set-level records** (section 3.5), the only code that writes
   a set-level field of the result. The result is built with a full struct
   literal (no `..base`, no `clone()` of `F` or of `ES`), so a field that is not
   in the table does not compile, and a field added to `EditSet` later is a
   compile error until someone gives it a rule.

6. **Representation chosen per destination.** A root row of the pass is written
   out as literal bytes only when its own settled span holds an insertion mark
   (`SettledSpan::has_insertions`, `compose.rs:48`); every other row keeps its
   pieces and goes through `slice_t1_range`. The pass-wide switch at `:226` is
   deleted. This is what makes an insertion in another file unable to change
   the pieces (and so the tags) of a destination.

After this, the two representations still exist for bytes, where I4 proves them
equal, and for nothing else. Route dependence of a record is not tested away;
there is no place left to write it.

### 2.3 Cost

Flat sets of the real migration hold 1,500 to 20,000 edits over 350 to 3,000
files.

- Record function: one binary search per copy segment into the file's root
  spans, plus a fold proportional to the size of the provenance taken. Linear in
  edits plus copies; milliseconds.
- Set-record table: one projection per placed record, a binary search each.
- `settle_to_flat` through `flatten(F0, ...)`: the cluster walk over an empty
  base, linear.
- Per-destination representation: less work than today, since insertion-free
  destinations of a pass with insertions are no longer written out, and the
  flat set keeps `Copy` pieces there instead of literal text.
- Unchanged: a pass with insertions still builds the post-image of every file
  of `F` once (`overlay_files_of`, `:231-245`). Restricting that to the files
  the pass names is a later saving, not part of this unit.

### 2.4 What is deleted or replaced in `flatten.rs`

| Today | Becomes |
|---|---|
| `settle_to_flat_with_rungs` as a public route (`:78-170`) | internal `lift`: rows of the pass in its base coordinates, no provenance; the public name wraps `flatten(F0, ...)` |
| `absorb_node_provenance` (`:427-478`) | deleted; `records::contributors` |
| `include_settled_writers` (`:621-684`) | deleted; the same function serves both representations |
| provenance merges in `expand_copies` (`:563-584`), `slice_base_edit` (`:1215`), `emit_root_cluster` (`:1098-1124`), `normalize_zero_width_adjacency` (`:1287-1295`) | member lists concatenated; no record touched |
| `edit_from_provenance` (`:1329-1355`) | `records::fold`, called once per output edit |
| `carry_residue` (`:784-832`), the field handling of `assemble_flat_set` (`:834-861`), the base clone (`:693`), the pass clone (`:154-163`) | `records::set_records` with the table of section 3.5 |
| `materialized: Option<&EditSet>` (`:226`, `:703-707`) | the per-row predicate |
| the "already flat" branches (`:92-97`, `:216-218`, `:709-717`) | refused |

## 3. The record model

`F` is a flat set over `T(0)`. `ES` is an accepted pass set over
`T(k-1) = apply(F, T(0))`. `F' = flatten(F, ES)`.

### 3.1 Normal form of a flat set (N)

- Root edits only. A `Copy` piece names raw `T(0)` bytes and carries nothing.
- The existing geometry rules (a zero-width edit never meets a replace endpoint
  or another zero-width edit).
- New: two edits that touch and both write nothing are one edit. Stated without
  reference to code: **the edits of a flat set are, one to one, the root spans
  of the overlay built from it.** The overlay builder is the authority
  (`compose.rs` `push_settled_span`, `:960-980`); the blame lookup at
  `passes.rs:544-547` depends on it.

Row identity (which sites share a row) is therefore a function of the bytes and
ranges alone.

### 3.2 Footprints and segments

Every row `R` of `F` has a pre range `[pre_lo, pre_hi)` in `T(0)` and a post
interval `[post_lo, post_hi)` in `T(k-1)`. A pure deletion has an empty post
interval: a seam at `post_lo`.

A range `X = [lo, hi)` of `T(k-1)` **takes** `R` iff

    R.post_hi > lo  &&  R.post_lo < hi

For a row that wrote bytes this is "shares a byte". For a seam it is "strictly
inside". There is no second case and no test of `post_lo == post_hi` anywhere.

The **segments** of a copy `c` of the pass are `[c.lo, c.hi)` minus the ranges
of the replace edits `c` carries: the maximal runs of base-image bytes the
destination really receives.

Consequences, stated so they can be tested:

- A deletion at `c.lo`, at `c.hi`, or at the edge of a carried child is not
  taken. This is the conservative side: the destination's own site is always
  among its origins and stepping it back always removes the text, while a closed
  rule would blame a deletion that merely sits next to the copy. It also agrees
  with the two boundary rules the spec already has (cluster formation,
  `spans_interact` `:936-939`; residue projection, section 8.7.2).
- Bytes a carried child replaces are not taken; the child is a contributor
  itself and brings what its own copies take.
- Taking any byte of a row takes the whole row. Provenance is per flat edit, not
  per byte. This over-names when a copy cuts through a merged row; it is a named
  limit (L1), deterministic, and the same on every route.

### 3.3 Contributors and the fold

For a node `n` of the pass (a replace edit or an insertion):

    own(n)       = the row made from n alone: its origin (pass, site, rung,
                   insertion data), subjects, tiers, macro site, notes,
                   observers, votes, first
    inherited(n) = for every copy c of n:
                     every row of F that a segment of c takes
                     every node m that c carries (edits and insertions):
                       own(m) and inherited(m)

For an output flat edit `E` with members `(rows of F, root nodes of ES)`:

    contributors(E) = its member rows of F
                    + own(n) and inherited(n) for each member node n

Every per-edit record is one fold over that one set, in one order (member rows
of `F` in `T(0)` order, then pass nodes in ascending origin order, each followed
by what it inherits):

| Record | Fold |
|---|---|
| `origins` | sorted union |
| `subjects` (row and `Edit`) | sorted union |
| `tiers` | bitwise or |
| `macro_sites`; `Edit.macro_site` | sorted union; its first |
| `notes`; `Edit.notes` | sorted union, uncapped; its first `FIRST_MAX` |
| `Edit.observers`, `Edit.votes` | maximum; votes at least observers |
| `Edit.first` | first-seen order, cut to `min(FIRST_MAX, observers)` |
| insertion `inline` | per origin, from the destination's settling |

`inline` is the one value that comes from the byte stage. It is a fact about a
destination, and insertion identity already ignores it (`editset.rs:652-655`).

### 3.4 Cancelled rows and conservation

- **Conservation (R4).** Every origin of a live or cancelled row of `F`, and
  every edit and insertion of `ES`, is an origin of a live or cancelled row of
  `F'`.
- Cancelled rows of `F` are carried unchanged, in order. They have no footprint:
  nothing takes them and they join no cluster. New ones are appended in file
  (path) order, then range order.
- **Cancellation is per member, not per cluster.** A member row of `F` with an
  empty pre range (it only inserted) whose whole post interval is replaced by
  edits of `ES` becomes a cancelled row, the fold of that row and of the pass
  nodes that replaced its bytes, and is not a contributor of the live row. The
  head cancels only when the whole cluster is empty (`:1129-1131`), so an
  insertion deleted together with one neighbouring original byte stays on a live
  row and is counted as a live insertion, against the spec's sentence that an
  erased zero-width site "contributes no live insertion to the guard or counts".
  A member row that replaced original bytes stays live when overwritten: its
  site is still applied and stepping it back still matters.
- A deletion is never cancelled: it has a pre range, so it always has a live
  row, its own or the cluster that absorbed it. That answers "is a deletion
  outside every copy still represented": yes, there.

### 3.5 Set-level records: one rule per kind

One projection, `to_t0`, maps a place of `T(k-1)` to `T(0)`; it is today's
`original_range` (`:761-779`) and the spec text of section 8.7.2, applied to
every place of every carried kind, including `other` and `other_insert` of
refusals. Places of `F` are already in `T(0)` and are never projected again.

A flat set describes an image. It holds what a reader needs to judge or build
that image. What happened to a site during one pass stays in that pass's own
edit set, which the image history names.

| Class | Kinds | Rule for `F'` |
|---|---|---|
| Tables | `subjects` | union by id; an id present in both must be equal |
| | `rules` | `F`'s if not empty, else the pass's; both non-empty and different is `Invalid` |
| | `plan`, `transform`, `scheme` | must be equal in `F` and `ES`, else `Invalid` |
| Image claims | `changed` | `F`'s plus the pass's, places through `to_t0`, union by `(key, place, reason)`; `in_force` recomputed over `F'`'s edits |
| | `reports` | `F`'s plus the pass's, places through `to_t0`, union by the report |
| | `instances` | `F`'s plus the pass's, places through `to_t0`, kept when the place lies within an edit of `F'` or equals a carried refusal site |
| Admitted | `residue`, `refusals`, `insertions.refusals`, `pins` | when the pass has residue: all four of the pass, through `to_t0`, union with `F`'s by each kind's key; residue rows of one place union their evidence; on an equal refusal key the earlier pass's row stays. When the pass has no residue: none |
| Of the last pass | `basis`, `round` (maximum), `unparsed`, `counters` | the pass's |
| Pass outcomes | `kept`, `unresolved`, `unresolved_reasons`, `insertions.kept`, `insertions.unresolved`, `failures`, refusals and pins of a pass without residue | never in a flat set |
| Emptied | `groups`, `insertions.edits`, `insertions.groups` | empty (existing rule) |

Why "admitted only" for refusals (F14):

- The validator admits residue all or nothing: with residue present, every
  refusal must be residue-eligible, unpinned and matched by a residue site, and
  the reverse (`formats/editset.rs:1247-1283`). So "the refusals that support
  residue" is exactly "all refusals of a pass that has residue". No selection
  logic is needed in `flatten`, and the validator stays unchanged for every
  `F(k)`.
- "All refusals of every pass" does not compose: one pass's unadmitted refusal
  beside another pass's residue is rejected by that validator. Relaxing the
  validator for flat sets would lose the property the residue consumers rely on.
- An unadmitted refusal is a site without an edit. In the image that is plain
  unedited text, which the judge compares like any other (the multi-pass
  contract's I5). It is not a claim on the image.
- Refusals carry no pass number, and `to_t0` is lossy (two sites inside one
  inserted text project to one point). Carrying more of them projected would
  add records that cannot be told apart.

`changed` is an image claim because `declared` reads it
(`declared.rs:91`): at the head a pass's exemptions survive `settle_to_flat` and
are dropped by `flatten`, so a `Declared` built from `F(k)` on the driver's
route has none. `reports` and `instances` are placed here on the same principle;
their flat-set readers were not traced (section 8), and moving a kind to another
class is one line of the table, the same for every entry.

## 4. Invariants and oracles

To be named in the spec next to I4.

| Id | Statement |
|---|---|
| N | Normal form: the edits of a flat set are one to one the root spans of its overlay; root edits only; copies carry nothing. |
| R1 | Record function: every per-edit record of `F'` equals the fold of section 3.3 over the contributors computed from geometry. |
| R2 | Route independence: (a) `settle_to_flat(ES)` and `flatten(F0, ES)` are equal in every field; (b) writing out every destination instead of only those that need it changes nothing but the `Copy` or literal form of pieces: equal ranges, bytes, spelled and dependent landings, rows, per-edit fields, cancelled rows, set-level records. |
| R3 | Irrelevance: adding to `ES` an edit or insertion `x` changes no row that does not name `x`, and no set-level record. |
| R4 | Conservation (section 3.4). |
| R5 | Set records: each kind equals its rule of section 3.5; `F'` validates; residue and refusals correspond exactly. |
| R6 | Units: `flatten(F, empty pass)` equals `F` except the last-pass kinds. |

Oracles, all over the existing wide generator (seed `0x5eed`, three files,
three passes, `SLIP_I4_TRIALS`), extended once to generate set-level records
(refusals with and without residue, with `other` and `other_insert`; `changed`;
reports; empty pin entries on admitted sites; distinct `observers`, `votes`,
`first`, tiers, macro sites and notes per edit).

- **R1.** Replace `check_copy_writers` (`tests/flatten/wide.rs:568-651`) by a
  per-byte labelling of `T(k-1)`: every byte labelled with the row of `F` that
  wrote it, every seam with its deletion; a destination's expected contributors
  are the labels inside its copies' segments (seams strictly inside), its
  carried nodes, and its members by containment in the output range. No branch
  on `set.insertions.edits.is_empty()`. Compare every field of the table of
  section 3.3, not origins and subjects only.
- **R2a.** `check_stage` computes pass 1 both ways and asserts equality of the
  whole `EditSet`. After the restructuring this cannot fail; it stays as the
  test that fails if a second route is written again.
- **R2b.** A test-only switch forces every destination to be written out. For
  every trial compare the canonical form listed in R2.
- **R3.** For every valid `(F, ES)` of the generator, build `ES+x` twice: `x` a
  literal insertion in a fresh fourth file that no edit names and no copy reads
  (the cheap, exact form); and `x` a random extra edit or insertion in an
  existing file, kept when `ES+x` is valid. Compare by path. Every row of the
  second result that does not name `x`'s origin equals a row of the first in
  range, bytes, landings and records; every row of the first that has no equal
  lies within a row that names `x`; set-level records are equal after removing
  `x`'s file.
- **R4.** The existing `recorded` closure of `check_stage`, kept.
- **R5.** An independent projection in the test (per-byte map from `T(k-1)` to
  `T(0)` built by applying `F`), compared with `to_t0` for every placed record;
  `validate()` on every result; no composition error on any valid trial.
- **N.** Build the overlay of every result and compare span pre ranges with the
  edit ranges, per file.

Findings mapped (rounds 2 to 4, by description):

| Finding | Caught by |
|---|---|
| Round 2: a residue-only accepted set aborted | R5 (the generator makes residue-only passes; a composition error fails the trial) and R2a |
| Round 2: a call-site mutant of the map job survived | not a record finding; outside this model |
| Round 3: surviving mutants in the residue projection | R5's independent projection, on every placed kind |
| Round 3: a carried overwrite named a replaced writer | R1 (segments exclude the bytes a carried child replaces) |
| Round 3: file numbering after a file disappears | R3's comparison by path, and R2a |
| Round 4, F13 | R3 with `x` in a fresh file (the reported example exactly), and R1 without the route branch |
| Round 4, F14 | R2a, with a generator that makes a refusal without residue; R5 for later passes |
| Round 4, F15 (spec names stale tests) | the spec sentences name the invariants and these oracles |

## 5. The shapes, walked against the model

The four shapes of the multi-pass design's section 4.1, and the others asked
for. "Home" is the row at the site's own `T(0)` place.

| Shape | Origins, subjects, per-edit fields | Cancelled | Residue and refusals |
|---|---|---|---|
| Range in bytes `F` left unchanged | the pass node alone | none | exact offsets |
| Range inside text a row of `F` wrote | the row and the node (members of one cluster) | per member when the row only inserted and is wholly replaced | the row's whole pre range; a point at its start |
| Range inside a copy piece of `F` | as the previous line, in that destination only; the other destination's row is untouched | as above | at the destination's place in `T(0)`, not at the copy's source |
| Range straddling written and original bytes | every absorbed row and node | none (the union has a pre range) | union of the gap part and the rows' pre ranges |
| One source, two destinations | each destination computes `inherited` on its own; equal segments give equal inherited sets | independent | not duplicated: a placed record is projected at its own place, never along a copy |
| Three passes | a pass-3 copy of a pass-2 destination takes that row whole, so pass-1 origins travel without any rule about depth | carried unchanged | pass-2 places already in `T(0)`; only pass-3 places go through `to_t0` |
| Cancelled site inside a copied range | not taken (no footprint) | stays as it is | n/a |
| Residue site inside a copied range | n/a | n/a | stays at home; see candidate 12 |
| Refusal whose `other` lies in text a later pass rewrote | n/a | n/a | `other` was projected when its pass was composed; it is a `T(0)` place and is not touched again |

## 6. Candidate defects at the head (read, not run)

1. **Per-edit counts differ by route.** A destination that carries a child, or
   takes a row of `F`, gets the child's or row's `observers`, `votes` and
   `first` on one path and not the other: `expand_copies` `:572-580` and
   `slice_base_edit` `:1215` merge provenance only; `absorb_node_provenance`
   `:441-458` and `emit_root_cluster` `:1103-1109` merge all four.
2. **Piece tags differ by route.** A later pass copies text in which `F` holds a
   `Spelled`, `Identifier` or `Dependent` piece. The slice path keeps the piece
   (`:1233-1235`); the materialized path settles against plain bytes
   (`:222-223`) and writes a literal. `Declared.tokens`
   (`declared.rs:92-105`) and the spelled landings then depend on whether the
   pass holds an insertion anywhere.
3. **Row granularity differs by route.** Two touching pure deletions of one pass
   are one settled span (`compose.rs:960-980`) and two flat edits on the slice
   path. Across passes, a deletion that starts at an earlier deletion's seam
   never joins it (`:936-939`). The overlay joins both, and the blame lookup by
   exact range (`passes.rs:544-547`) then finds no row.
4. **The two one-pass routes differ without any refusal.** Route a keeps nested
   edits and does not name a carried child on its destination (`:115-123`);
   `flatten(F0, ES)` expands and names it (`:560-585`) and replaces overlapped
   sources by literals (`:592-615`).
5. **Set-level kinds of a pass dropped by `flatten`, kept by `settle_to_flat`:**
   `changed`, `kept`, `unresolved`, `unresolved_reasons`, `reports`, `failures`,
   `instances`, `pins`, `insertions.kept`, `insertions.unresolved`, `counters`,
   `unparsed` (`:834-861` starts from the base; `:154-163` from the pass).
   `changed` reaches `Declared`.
6. **Abort.** `F` with a refusal and no residue (route a or b) composed with a
   pass that has residue fails validation (`formats/editset.rs:1281`) at
   `:858`. Removing the early return at `:790` makes the same abort reachable on
   the driver's route, in either order of the two passes.
7. **`other_insert` is not projected and not renumbered.** `carry_residue`
   rewrites `file`, `at` and `other` of an insertion refusal (`:807-811`) and
   leaves `other_insert` with the pass's file index and base-image offset.
8. **Refusal evidence dropped on an equal key.** Two passes refusing one
   projected site with one cause and subject keep the first row whole
   (`:805-806`); `other`, `reason`, `observers`, `first` of the second are gone.
   Residue rows union their evidence (`:823-831`); refusals do not. The model
   states "the earlier pass's row stays"; today it is an accident of a stable
   sort.
9. **Places wholly inside inserted text collapse.** `original_range` maps a
   non-empty range that lies inside the output of a zero-width row to `(p, p)`
   (`:763-778`). Distinct sites then share a key, and a kind that requires
   `lo < hi` may fail validation (not checked which do).
10. **A deleted insertion counted as live** unless nothing else is in its
    cluster (`:1129-1131`); see section 3.4. Readers: `editset.rs:646-660`,
    `judge_pairs.rs:71`.
11. **Silent agreement on tables.** `plan` and `transform` are never compared;
    differing non-empty `rules` resolve to `F`'s without an error (`:852-854`);
    a subject id present in both keeps `F`'s entry (`:847-851`).
12. **A residue site whose text a later pass moves** keeps its home place; the
    destination has no residue record. Whether that is a defect depends on how
    the judge reads residue (not traced). It fails toward a refutation, not
    toward acceptance, if residue is a permission.
13. **Instances dropped when their edit merges.** `prune_unmatched_instances`
    keeps an instance only at a range equal to an edit or a refusal site
    (`:1467-1476`); a zero-width neighbour merged by
    `normalize_zero_width_adjacency` widens the edit and the instance goes.
14. **Origins that can vanish with no cancelled row:** `push_settled_span`
    drops a span with empty pre and post together with its nodes
    (`compose.rs:961-963`), and `emit_settled_file_edits` skips an empty
    zero-width span (`:382-384`). Probably unreachable for valid sets; R4 covers
    it.

Named limits that stay (they are deterministic and route-independent):

- L1. Provenance is per flat edit: taking one byte of a merged row takes all its
  origins.
- L2. A deletion at the exact boundary of a copied segment is not an origin of
  the destination.
- L3. On a destination that is written out because it carries an insertion, a
  tag of `F`'s text is still lost. Closing it needs the settler to say which
  settled bytes are verbatim source runs; that is a change to the settling
  stage and a later unit. The round pins the direction with a test: the lost
  tag costs a permission (a refutation), never grants one.
- L4. `to_t0` is lossy for places inside inserted text.

## 7. Work order

No new plan-time refusal class, gate or certificate. Nothing in `flatten`
reads program text; token boundaries stay Kiln's (`InsertEdit.token`, through
the layout's carried insertions). No Slip code derives a Kiln record.

1. **Spec first.** In section 8.7: the normal form, footprints and segments,
   the contributor fold, cancellation per member, the set-record table,
   invariants N and R1 to R6 beside I4. Replace "every prior writer whose bytes
   it takes" by "every row of `F` a segment takes". Each sentence names the
   oracle that pins it (closes F15).
2. **Confirm three reads before coding** (one search each): no caller composes
   an already-flat `next`; who reads `reports` and `instances` from a flat set;
   which placed kinds require `lo < hi`. Adjust the table's classes if a reader
   is found; nothing else in the design moves.
3. **Generator and oracles.** Extend the wide generator with set-level records
   and distinct per-edit fields; write the oracles of section 4 against the
   current code. Expected: R1, R2a, R2b, R3, R5 and N fail. Record which, with
   one shrunk case each. A candidate of section 6 that does not fail is
   reported as not reproduced, not fixed anyway.
4. **Single entry and normal form.** `settle_to_flat` becomes the wrapper;
   route e refused; the validator's flat branch rejects nested edits, carrying
   copies and touching empty rows; `normalize` joins touching empty rows.
5. **`records.rs`.** Members through the byte stage; `contributors` and `fold`;
   delete the code of section 2.4's first five rows. Cancellation per member.
6. **Set-record table.** `set_records` with the full struct literal; delete
   `carry_residue` and the field handling of `assemble_flat_set`.
7. **Per-destination representation.** Stop rule: if any byte of any wide trial
   or of the corpus I4 assertion changes, stop and report; do not adjust the
   byte stage to fit.
8. **Permanent tests** (none prefixed `zz`): the two round-4 probes; one test
   per candidate of section 6 that reproduced; the L3 direction test; the
   oracles in both wide runs.
9. **Mutants, listed in the handback:** drop one fold field; make `takes`
   closed at either end; add back a test of `post_lo == post_hi`; skip
   `inherited` for a carried insertion; cancel per cluster; carry a refusal of
   a pass without residue; leave `other_insert` unprojected; drop `changed` of
   the pass; add a field to the result through `..base`. Each must be killed.

Done for the round means: I4 and the one-pass byte identity unchanged (same
trial counts, same corpus assertion result); N and R1 to R6 hold in both wide
runs at the usual 200,000 trials; no function outside `records.rs` builds a
provenance row or writes a set-level field of a flat set; the handback lists
every candidate of section 6 as reproduced and fixed, not reproduced, or a
named limit; every mutant of step 9 is killed.

## 8. Not determined by reading

- Whether anything reads `reports`, `instances`, `kept` or `unresolved` from a
  flat set (only `declared` and the driver were traced). The table's classes
  for those kinds rest on the principle of section 3.5.
- Whether the driver builds the final `Declared` from `F(n)` or from its
  per-pass frames. If from frames, candidate 5 costs nothing today and still
  has to be one rule.
- Whether an insertion-free settled span is always byte-identical to the
  symbolic expansion of its nodes (step 7 assumes it; I4 over the wide run with
  insertions decides it).
- Whether the validator accepts a refusal or residue row with `lo == hi`
  (candidate 9).
- Whether touching pure deletions occur in the overlay builder's non-settled
  path exactly as in `push_settled_span` (candidate 3 assumes the same join).
- How the judge consumes residue places (candidate 12), and whether the
  guarded-pair fallback is wanted for an insertion whose home row also absorbed
  a later edit (today: more than one origin, so pins).
- The replay cost of F13's decision on real runs: how often a refuted moved
  block names an earlier pass's deletion that was not the cause. The driver's
  replay log (`refuted`, `dropped`) measures it; if it is high, the remedy is in
  the driver's choice among hits (latest pass first), not in the record.
