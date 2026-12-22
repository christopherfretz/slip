# WP-545 design: allowances for unparsed observers

Status: revision 2 of this note. It replaces the definition of coverage of
revision 1 (this file at `251edc12d`), which the branch head `f14166407`
implements. Everything else of revision 1 stands unless section 10 says
otherwise.

Read for this revision: Slip at `f14166407`; Kiln at `406a83cea`, the
revision that head pins, compared with Kiln main `ec5500e90`
(`crates/kiln_pp` and `spec/pp.md` are identical at both). Items marked
*(inferred)* were not verified in code; section 11 lists them.

## 1. Where the rule stood, and the class it kept missing

An allowance (`--allow-unparsed <main>`) lets a run be accepted although a
named observer does not parse (a **gap**). The run then prints that these
files were not edited and not checked. The danger is one class:

> An accepted run contains an edit whose only real reader is a gap, and the
> run does not name the edit.

The class has appeared three times:

1. **Tree image.** The first rule took a gap's changed inputs from the
   gap's own input tables. A failed parse has a partial table, so an edit
   to a file the gap never reached was invisible. Revision 1 stopped using
   gap tables and made the tree form unusable.
2. **Hard link.** Coverage matched by path only, so a gap reading an edited
   file under another name passed. Revision 1 added identity for mains and
   made coverage a property of compared readers only.
3. **A file only probed.** Revision 1 says a changed file is covered when a
   compared reader's post input table lists its path, size and content.
   That table lists every file the front end consulted
   (`crates/slip_kiln/src/parse.rs`, `collect_inputs`), including a file
   that `__has_include` only looked for. A reader that never opened the
   text covered an edit to it, even an edit that wrote text that is not
   C++.

Each time the rule tested something near "a compared reader read the
edit" (a table of the gap, a path, an input list) instead of that fact
itself. The third repair suggested in review, "cover only from inputs
whose buffer the post parse entered", is a fourth proxy: a reader that
enters the file and skips the conditional group the edit is in has read
none of it. Revision 1 listed that case as a limit. It is the class.

This revision defines the fact and asks the front end for it.

## 2. The rule

The premise "the gap did not read the edit" cannot be proven per gap, and
no front-end record would fix that: a gap is a file the front end cannot
parse, so what it would read under the production compiler is unknown past
the first error. **The rule does not depend on what a gap read.** It
depends only on what compared readers compiled.

### 2.1 Definitions (overlay form)

- **Changed input**: an overlay file with `pre != post`. Call the set C.
  Overlays create and remove nothing (`edits.md` §7.1), so C is closed.
- **Identity**: the path, plus (device, inode) from `stat`.
- **Compared reader**: a reader whose report state is `verified` or
  `mismatch`, as `Report::add_at` assigns it after every demotion. This
  implies map OK, post OK, this run's shard, a verdict against that map,
  and all guards passed.
- **Edit span**: one `OverlaySpan` of a changed file: a pre range
  (`pre_lo..pre_hi`, the text the edit removed) and a post range
  (`post_lo..post_hi`, the text it wrote). A span has a **pre side** if its
  pre range is not empty and a **post side** if its post range is not
  empty. A changed file that carries no spans (an `OVLY` version 1
  overlay) has one span: the whole pre file and the whole post file. The
  verify job already checks spans against the bytes (`verify.md` §5.3), so
  every changed byte of a loaded file lies in a span.
- **Compiled**: a reader compiled a byte range of a file in one image when
  its front end, run on that image, **entered the file as source** and
  **interpreted every byte of the range**:
  - a byte of a token is interpreted when the token reached the parser, or
    the preprocessor used it up in a directive it executed or in a macro
    invocation that happened. A replacement list is only stored by its
    `#define`; its tokens are interpreted when an expansion uses them;
  - a byte of no token (white space, a comment) is interpreted when the
    preprocessor passed over it in text it was compiling;
  - nothing else is interpreted: text in a skipped conditional group, the
    operand of a condition that was not evaluated, a replacement list that
    was never expanded, an argument that was substituted nowhere, a pragma
    the front end ignored, and all text of a file that was only probed
    (`__has_include`, `__has_include_next`, `__has_embed`), only embedded
    (`#embed`), only imported, or only read for its size and digest;
  - where the front end cannot say, the range is not compiled.

  The exact contract is the front end's (section 4).
- **Side read**: the pre side of a span is read when some compared reader
  compiled the span's pre range in the pre image. The post side is read
  when some compared reader compiled the span's post range in the post
  image. One reader must compile the whole range of a side. The two sides,
  and different spans, may be read by different readers.
- **Covered**: a changed file is covered when every side of every one of
  its spans is read.
- **U**: the uncovered members of C, plus any member of C that is a gap's
  main by path or by identity.

### 2.2 Why per span, per side, and why this line

*Per file is wrong.* A reader that enters a file vouches only for what it
compiled of it. A skipped group, an unexpanded macro, a dropped argument
are text of an entered file that the reader's two parses cannot tell
apart from any other text. Its verdict about an edit there is empty.

*Both sides are needed.* A verdict compares a reader's pre parse with its
post parse. An edit that deletes a block only the gap compiled leaves
nothing in the post image to be unread, and still no compared reader ever
saw what changed. So removed text must have been compiled before the edit,
and written text after it. An insertion has only a post side and a
deletion only a pre side.

*The line is the front end's reading, not the verdict's reach.* A reader
is a real reader of text when its front end interpreted it. Whether the
reader's outcome then shows a difference is the strength of verification
by outcome, which is the same for every accepted run, with or without a
gap (section 7). The test that separates the two: text a reader did not
compile can be replaced by anything, C++ or not, and both of its parses
stay equal. Text it compiled cannot.

*The invariant.* If a run is accepted with a usable allowance, U is empty,
so every side of every span of every changed file was compiled by a reader
that has a verdict. No edit has a gap as its only real reader. If any side
is unread, the file is in U, U is printed, and every allowance is
withdrawn.

### 2.3 Usable allowance, acceptance, listing

Unchanged from revision 1, with the new meaning of covered.

A gap's allowance is **usable** only when all of these hold:

- its main is named exactly and its map is `diagnosed` or `rejected`;
- the image is an overlay, or there is no image (a refused set);
- U is empty;
- its main and every member of C have an identity;
- its main is not in C by path or by identity.

Any uncovered edit withdraws every allowance, because it cannot be
attributed to a gap.

Acceptance: every gap row needs a usable allowance. A requested allowance
withheld for an edit or identity reason gives `not_verified`.

Listing:

- `unparsed_allowed`: gaps with a usable allowance.
- `unparsed`: all other gaps, with a reason: `not_named`, `tree_image`,
  `main_edited`, `no_identity`, `uncovered_edit`, in that order of
  precedence, and `map_failed` (section 9).
- `unverified_by_unparsed`: U, as paths, whenever any gap row exists.
- `allowance_unused`: as today.

**Tree form (identity image included): an allowance is never usable**
(`tree_image`, verdict `incomplete`), as in revision 1.

## 3. One place

The decision stays in `Report`, keyed on the state the report assigns, so
both surfaces get it from the same `add` paths.

`crates/slip_model/src/overlay.rs`:

- one function on `OverlayFile` that yields its edit spans, including the
  one whole-file span of a changed file without spans. The worker and the
  report both use it, so they cannot number spans differently.

`crates/slip_kiln`:

- one thin function on `Unit` that asks the front end's query for a file
  and a byte range (section 4). It refuses (answers "not compiled") unless
  the record is `PpRecordScope::Full` and the buffer's load report is
  clean; offsets are file offsets only then (`ranges.rs` already relies on
  this). No other logic.

The verify job (`crates/slip_cli/src/verify_job.rs`, `worker/post.rs`),
only when the job's `coverage` flag is set and the job is about to write an
OK shard with a verdict:

1. **Post side.** For every changed overlay file that the post parse
   entered as an overlay buffer (`worker/post.rs::reads` gives
   `Read::Overlay`; a consulted path has no buffer), ask the query for the
   post range of each span that has a post side. Keep the indices answered
   yes.
2. **Pre side.** If some changed file has a span with a pre side and the
   map's inputs list that file with its `pre` size and content: run the
   front end once more, on the pre image (the same command, no overlay).
   Require status OK and an input table equal to the map shard's `inputs`
   (the job already holds them for the drift guard); otherwise keep
   nothing. For every changed file that this run entered as a disk buffer
   with the `pre` size and content, ask the query for the pre range of each
   span that has a pre side. Keep the indices answered yes. Only one front
   end is alive at a time.
3. Write the kept indices as shard section 16, `coverage` (below). Add two
   counters: `verify.coverage.queries` and `verify.coverage.pre_runs`.

`spec/model.md` §8: section 16 `coverage`, which the table reserved for
use with the preprocessing record. Phase `verify`, status `ok`, critical.

```
Coverage  := files: list<FileCover>    strictly ascending by file, not empty
FileCover := file: uv                   index in the overlay's files
             pre:  list<uv>             span indices whose pre range this observer compiled
                                        in the pre image, strictly ascending
             post: list<uv>             the same for post ranges in the post image
                                        (not both empty)
```

The `coverage` flag is a field of the verify job and part of its identity.
Both surfaces set it by one shared function: the image is an overlay and
some named main has a `diagnosed` or `rejected` map. A run without such a
gap pays nothing and its shards are the ones it writes today.

`crates/slip_verify/src/run/coverage.rs`:

- `Allowances::compared(overlay, post)` keeps its call site in `add_at`
  (state `Verified` or `Mismatch`, after the residue demotion). It reads
  `post.coverage` instead of `post.inputs`. It takes a file's `post`
  indices only if `post.inputs` has the file's exact path with its post
  size and content, as today. An index the overlay does not have makes the
  whole section count for nothing.
- `Allowances` keeps, per changed file, the set of pre indices and post
  indices read so far. `coverage()` derives the covered files (every side
  of every span present) and calls `decide` as today. `decide` and its
  reasons do not change.

`crates/slip_cli/src/transform/check.rs` and `verify_cmd.rs`: set the job
flag; nothing else changes.

`spec/verify.md` §7.4: replace the sentences "A reader covers that entry
only when ... its post input table gives the exact path, post size and
post content digest. ... One compared reader suffices." with section 2.1's
definitions of edit span, compiled, side read and covered.

## 4. Front-end records

One is needed, and it is missing as a query.

The facts exist in Kiln's preprocessing record (`kiln_pp::PpRecord`, scope
`Full`, which Slip already sets): `conds()` and `group()` for skipped
groups and conditions not evaluated, `incs()` and `instances_of()` for the
instances of a file, `queries()` for `__has_include`, `fates()` for what
became of each written token (`crates/kiln_pp/src/record.rs`,
`record/fates.rs`, `record/stage3.rs`; `spec/pp.md`, "Preprocessing
record" and "Fates"). `FrontEnd.consulted` in
`crates/kiln_driver/src/front_end.rs` separates consulted files from
entered ones.

No single function answers "did this unit compile bytes `lo..hi` of this
file". Composing the tables in Slip would need token boundaries, the
tiling of directive lines and groups, and rules for the places where
`fates()` is documented to answer nothing (operators and parameters of a
replacement list, text in a skipped group). That is a second reader of the
source and a re-derivation of what the preprocessor decided, which Slip
does not build.

The request is `docs/requests/KR25-compiled-ranges.md`: one query,
`PpRecord::compiled(sm, file, range)`, answering yes, no with a reason, or
unknown; its contract byte by byte; one question (whether a run that stops
after preprocessing gives the same answers, which decides the cost of step
2 above); and the tests Kiln is asked to keep, among them a closed-world
check against the tokens the parser received.

There is no sound rule on today's records short of withholding every
allowance whenever the overlay changes a file, which would make the option
useless for a rename. So the unit is built on the Kiln revision that has
the query and lands when Slip's pin reaches it.

As in revision 1, the design does not ask for a closed input table of a
failed parse.

## 5. Test matrix

Unless marked, each row runs on both surfaces (check and standalone) and
must give identical `unverified_by_unparsed` and gap labels. The pair
helper in `crates/slip_cli/tests/rename/wp545_overlay.rs` already asserts
that agreement.

"Accepted" means state `verified`, exit 0, the gap `unparsed_allowed`, no
`unverified_by_unparsed`. "Blocked" means state `not_verified`, exit 1,
the gap `unparsed` with reason `uncovered_edit` unless another is given,
and `unverified_by_unparsed` listing the named file.

### 5.1 Rows of revision 1

Rows 1 to 20 of revision 1 stay, with these changes:

- Row 2 (shared header edited, a compared reader reads it in post): the
  fixtures edit a comment in text the reader compiles in both images. They
  stay accepted.
- Row 10 (unit level): also with a `coverage` section present in the
  forged shard. See `wp545_coverage_counts_only_for_a_compared_reader`.
- Row 11 (unit level): becomes
  `wp545_coverage_needs_the_matching_post_input`.
- Row 12 (include removed by the edit, the header also edited by a
  replacement): still blocked, now because no compared reader compiled the
  written text.
- Row 13 (post-only read by a compared reader) splits. In
  `wp545_check_post_only_read_of_parsed_reader_covers_gap_input` and
  `wp545_check_and_verify_agree_when_post_parses` the reader gains the
  include by an edit and the header edit replaces `/*gap*/`. That edit has
  a pre side that no compared reader compiled: **blocked**, U = {only.h}.
  The first test becomes
  `wp545_post_only_reader_does_not_cover_removed_text`; the second keeps
  its name and asserts the agreement of the two surfaces on the blocked
  result. A new accepted case,
  `wp545_post_only_reader_covers_inserted_text`, makes the header edit a
  pure insertion.

### 5.2 New rows: one fixture each, both surfaces

Base fixture: `src/a.cpp` parses and holds the renamed `f`; `src/bad.cpp`
is `#include "only.h"` followed by `missing_type broken;` and is the named
gap; `src/only.h` gets one hand-made edit E in addition to the rename.
All in `crates/slip_cli/tests/rename/wp545_overlay.rs`.

| # | Test | Fixture | Expected |
|---|---|---|---|
| 21 | `wp545_probe_only_reader_does_not_cover` | a.cpp has `#if __has_include("only.h")` / `#endif` and no include. E replaces `/*gap*/`. Second arm: E writes text that is not C++. | blocked, U = {only.h} |
| 22 | `wp545_has_include_next_probe_does_not_cover` | `-Iinc1 -Iinc2`; `inc1/only.h` asks `__has_include_next(<only.h>)`; a.cpp includes `<only.h>`; bad.cpp includes `inc2/only.h`; E edits `inc2/only.h`. | blocked |
| 23 | `wp545_embed_only_reader_does_not_cover` | a.cpp reads only.h with `#embed` only. | not accepted; the gap is `unparsed`, `uncovered_edit`; U = {only.h} |
| 24 | `wp545_include_skipped_by_an_outer_guard_does_not_cover` | only.h has an include guard; a.cpp defines the guard macro, then includes only.h. E is inside the guard. | blocked |
| 25 | `wp545_second_inclusion_is_covered_by_the_first` | only.h starts with `#pragma once`; a.cpp includes it twice. Second arm: an include guard. | accepted |
| 26 | `wp545_edit_in_a_group_no_reader_takes_does_not_cover` | E is inside `#ifdef GAP_SIDE` in only.h; only bad.cpp defines `GAP_SIDE`. Arms: `#if 0`; the `#else` of a taken `#if`. | blocked |
| 27 | `wp545_edit_in_a_condition_no_reader_evaluates_does_not_cover` | only.h has `#if 1` / `#elif GAP_SIDE` / `#endif`; E changes the `#elif` operand. | blocked |
| 28 | `wp545_edit_in_a_replacement_list_no_reader_expands_does_not_cover` | only.h defines `CALL(x)`; a.cpp never expands it; E changes its replacement list. Control arm: a.cpp expands `CALL`; then the gap is `unparsed_allowed` and U is absent, whatever a.cpp's verdict. | blocked; control covered |
| 29 | `wp545_edit_in_an_argument_no_reader_substitutes_does_not_cover` | only.h defines `CHECK(e)` empty under `QUIET` and as `(void)(e)` otherwise, and uses `CHECK(v + 1)` in an inline function. a.cpp's command has `-DQUIET`. E changes the argument. | blocked |
| 30 | `wp545_removed_text_no_reader_compiled_does_not_cover` | only.h holds a whole `#ifdef GAP_SIDE` ... `#endif` block between compiled lines; E deletes the block. | blocked |
| 31 | `wp545_removed_text_a_reader_compiled_is_covered` | E deletes a declaration that a.cpp compiled and does not use. | accepted |
| 32 | `wp545_inserted_text_in_a_skipped_group_does_not_cover` | E inserts a declaration inside the empty `#ifdef GAP_SIDE` group. | blocked |
| 33 | `wp545_spans_compiled_by_different_readers_cover_together` | only.h has `#ifdef SIDE_A` ... `#else` ... `#endif`; a.cpp has `-DSIDE_A`, `src/other.cpp` does not; one edit in each arm. Second arm: without other.cpp. | accepted; second arm blocked |
| 34 | `wp545_edit_a_reader_parsed_but_never_instantiated_is_covered` | E changes a dependent member name in a template of only.h that a.cpp never instantiates. | accepted (the limit of section 7, pinned) |
| 35 | `wp545_edit_in_a_pragma_no_reader_acts_on_does_not_cover` | E changes the operand of a pragma no front end knows. | blocked |
| 36 | `wp545_edit_in_a_recoded_file_does_not_cover` | only.h holds a byte sequence that is not UTF-8, in a comment away from E *(inferred: the parse stays OK)*. | blocked |
| 37 | `wp545_run_without_a_gap_asks_nothing` | Row 2's fixture without the gap, and with the allowance named but unused. | accepted; no `coverage` section; `verify.coverage.pre_runs` is 0; the verify job id equals the id without the option |

Standalone only, in `crates/slip_cli/tests/verify/wp545.rs`:

| # | Test | Fixture | Expected |
|---|---|---|---|
| 38 | `wp545_overlay_without_spans_needs_the_whole_file_compiled` | A hand-made version 1 overlay. Arm 1: a.cpp compiles all of only.h. Arm 2: only.h also holds a group a.cpp skips, away from the changed bytes. | arm 1 accepted; arm 2 blocked |

### 5.3 New rows: unit level, forged shards

In `crates/slip_verify/tests/agreement.rs`:

| # | Test | Shape | Expected |
|---|---|---|---|
| 39 | `wp545_coverage_counts_only_for_a_compared_reader` | A shard with a full `coverage` section whose state is `unverifiable`, `failed`, stale, or demoted by residue. | covers nothing |
| 40 | `wp545_every_span_and_both_sides_are_needed` | A file with two spans; shards that give one span, or one side. | uncovered until all are present |
| 41 | `wp545_sides_and_spans_may_come_from_different_readers` | Reader A gives the pre side of span 0, B its post side, C span 1. | covered |
| 42 | `wp545_shard_without_coverage_covers_nothing` | A compared reader whose inputs list the path with the post size and content, and no section 16. | uncovered |
| 43 | `wp545_coverage_needs_the_matching_post_input` | Section present; the input entry is absent, or has another size or digest. | post indices ignored |
| 44 | `wp545_coverage_index_outside_the_overlay_covers_nothing` | A span index past the file's spans, or a file index that is not a changed file. | section ignored |
| 45 | `wp545_a_side_that_is_empty_needs_no_reader` | An insertion with only its post index; a deletion with only its pre index. | covered |

In the verify job's tests (`crates/slip_cli`):

| # | Test | Shape | Expected |
|---|---|---|---|
| 46 | `wp545_pre_image_run_must_read_the_maps_inputs` | The pre-image run's input table differs from the map shard's. | no pre index written |
| 47 | `wp545_coverage_is_asked_only_of_entered_buffers` | A changed file that the post parse only consulted. | no index written for it |

Kiln keeps the reproductions of the request as its own tests.

### 5.4 Mutants and the rows that kill them

Those of revision 1 stay. New:

| Mutant | Killed by |
|---|---|
| cover from the post input table (revision 1's rule) | 21, 22, 42 |
| cover when the file was entered (per file) | 24, 26, 27 |
| count a live group as compiled without asking for token fates | 28, 29 |
| count an `#embed` read | 23 |
| ignore the pre side | 30, row 13's blocked case |
| ignore the post side | 32, row 12 |
| any span instead of every span | 40 |
| require one reader for both sides or for all spans | 41, 33 |
| require a reader for an empty side | 45, 31 |
| count a reader's coverage before its final state (the residue demotion included) | 39 |
| treat a missing section as full coverage | 42 |
| drop the input check beside the section | 43 |
| treat a changed file without spans as covered once entered | 38 |
| skip the equality of the pre-image run's inputs with the map's | 46 |
| ask about a buffer whose offsets are not the file's | 36 |
| compute coverage in every run, or leave the flag out of the job identity | 37 |

Every probe of the review rounds lands as a permanent test that is not a
`zz` test.

## 6. Delete rather than fix

As revision 1, plus:

- the body of `Allowances::compared` that reads `post.inputs` to decide
  coverage (the input check stays only as a guard beside the section);
- the `covered: BTreeSet<usize>` that is filled per file as shards arrive;
  it becomes a value derived from the per-span sets;
- the spec sentence "One compared reader suffices" and the limit of
  revision 1's section 7 that begins "Coverage means one compared reader
  saw the edit".

## 7. Remaining limits, and why each is not the class

**Limits of verification by outcome, not of this unit.**

- *Compiled, with no effect a compared reader's outcome shows.* A template
  that no compared reader instantiates, a declaration none of them uses, a
  macro name none of them reads, an unknown attribute's arguments. A
  compared reader's front end interpreted the text, so the gap is not its
  only real reader. What the verdict then says is what verification by
  outcome says about such text in any run. The same edit in a plan where
  every observer parses is accepted too: for a declared dependent token no
  observer instantiates, with the label `not_instantiated` (`edits.md`,
  residue; WP-294), and for other such text with no label. Row 34 pins
  this so that a change of the line is deliberate.
- *The gap's own use of covered text.* Unchecked, including under the
  gap's own macros and language mode (a trigraph, a raw string in an older
  standard). That is what the allowance asks for; the report says the gap
  was not checked.
- *White space and comments* in compiled text count as read. No front end
  gives them a meaning.

**Refusals that could have been accepted.** All are named in the report by
`uncovered_edit` and the file.

- An edit no compared reader compiled, in a file the gap does not read
  either. Not provable, as in revision 1.
- A side must be compiled whole by one reader. A span that two readers
  compile half each is uncovered. Spans from `slip_apply` are one piece
  each, so this needs a hand-made span.
- A version 1 overlay has one span per file. An allowance is then usable
  only if a compared reader compiled the whole file in both images.
- A file a compared reader reads only by `#embed`, or imports as a header
  unit, is not covered.
- An edit inside a skipped group that changes where the group ends is
  uncovered although it changes what the reader compiles.
- A file whose buffer was recoded on load is not covered.
- Whatever the front end answers "unknown" for.

**Unchanged from revision 1.**

- Identity is `stat` at verify time. A file reachable through a mount that
  reports another device is not seen as an alias; this matters only for a
  gap's main.
- Drift is not detected under a gap: a file changed on disk since the map
  and read only by a gap goes unnoticed. The claim is about the overlay's
  edits.
- Tree-form allowances are gone until C can be enumerated from bytes.

**Cost.** In a run with a usable-allowance candidate, a verify job that
read an edited file runs the front end once more on the pre image. If Kiln
confirms that preprocessing alone gives the same answers, that run stops
after preprocessing. The counters of section 3 make the cost visible; it
is to be measured on the corpus slice before the unit lands. The
alternative, a table of uncompiled ranges in every map shard, would move
this cost to every map of every run; the definition allows that move later
without a change of rule.

## 8. Variants checked against the definition

| Variant | What a compared reader did | Outcome |
|---|---|---|
| Tree or identity image (happened) | not applicable | never usable, `tree_image` |
| Gap reads the edit through a hard link (happened) | compiled nothing of the file; a reader that enters the alias is refused by the worker and is not compared | blocked |
| `__has_include` only (happened) | consulted the path, entered nothing | blocked (21) |
| `__has_include_next`, `__has_embed` | the same | blocked (22) |
| A search that fails in one directory and finds another file | never read the edited file; it is in no input table | blocked (revision 1, row 8) |
| `#include` skipped by `#pragma once` or a recognised guard, an earlier inclusion entered | compiled the text in the first instance | covered (25) |
| File entered, guard macro already defined | entered; the body is one skipped group | blocked (24) |
| Edit in an inactive `#if` branch | entered, skipped the group | blocked (26) |
| Edit in the operand of a condition not evaluated | executed the line's name only | blocked (27) |
| Edit in a macro definition never expanded | stored the replacement list | blocked (28) |
| Edit in an argument never substituted (an assertion macro under `NDEBUG`) | dropped the argument | blocked (29) |
| Edit in a template never instantiated | the parser received every token | covered; limit of section 7 (34) |
| `#embed` | read bytes as data, not as source | blocked (23) |
| A module map, a response file, a file read only for a digest | no source buffer | blocked |
| A header unit or precompiled header | no entered instance; `spec/cdb.md` refuses `-include-pch` and `-imacros` commands | blocked |
| The same file entered several times with different live regions | a byte counts if compiled in any instance | covered where some instance compiled it |
| Two exclusive branches, each compiled by a different compared reader | each reader reads its own span | covered together (33) |
| Deletion of a block only the gap compiled | compiled none of the removed text | blocked (30) |
| Insertion into a skipped group | compiled none of the written text | blocked (32) |
| Include of the header removed by the edit; header replaced | compiled the removed text, not the written text | blocked (row 12) |
| Include of the header added by the edit; header replaced | compiled the written text, not the removed text | blocked (row 13) |
| An overlay without spans | must compile the whole file, both images | blocked unless it did (38) |
| A reader whose post parse is OK and whose verdict is absent, stale or demoted | not a compared reader | covers nothing (39) |

## 9. Other points of the last review

- **The transform harness against the verify rule.** The harness requires
  each unparsed row's `allowed` to equal membership in the test's allow
  list (`spec/harness.md`: "Each unparsed row's allowance must agree with
  exact membership in the supplied paths"). The verify spec is right: a
  named gap loses its allowance when U is not empty or its main is edited.
  The harness and its sentence change: a row may be allowed only if it is
  named, and a named row that is not allowed must carry one of the
  withdrawal reasons. This revision withholds more allowances, so the
  harness must not assume one.
- **The cause shown when only a withheld allowance blocks a result.**
  `slip apply` and `rename --patch` must name it. The stored result keeps
  each gap's reason; the commands print it instead of another cause or
  none.
- **Five mutants of the wiring that survived.** Each gets a test:
  the by-path clause for an edited main (a main in C by path, with no
  identity available, must give `main_edited`, not `no_identity`);
  coverage counted before the residue demotion (row 39); gap mains not
  looked up for a refused set; the map status of a named main dropped on
  the standalone surface; the gap's state label fixed to "never parsed"
  (assert the label of a gap whose map parsed and whose post failed, on
  both surfaces).
- **The cost of the rename test binary** (about 1.8 times main in CPU,
  from four processes per pair case). Not a reason to hold the unit, but
  section 5 adds pair cases, so it is fixed in the same round: one
  prepared rename per fixture shared by its cases, and every shape that
  needs no command line moved to the unit level (5.3). The binary stays
  under 1.5 times main.
- **A named main whose map worker was killed** shows `not_named`. That is
  false. Add the reason `map_failed` for a named main whose map has status
  `failed`. Small, and the reason list is being edited anyway.
- **Two equivalent mutants and one redundant line.** Remove the line.
  Record the two mutants beside the tests so they are not filed again.

## 10. What this revision changes in revision 1

- Section 1 described the head before revision 1. It is replaced by the
  history of the class.
- Section 2, "Covered": replaced. The input table no longer decides.
- Section 2, "Per reader, not per shard": stays, and is now also per span
  and per side.
- Section 3: `add_at` no longer marks covered indices from the verify
  shard's inputs. New: the job flag, the shard section, the pre-image run.
- Section 4, "None are needed": replaced. One Kiln query is needed.
- Section 5, rows 10 to 13: changed as listed in 5.1. Row 13's accepted
  cases become blocked.
- Section 7, "Coverage means one compared reader saw the edit, not that
  every configuration did": removed as a limit. The first half is now the
  rule in an exact form; the second half stays as "the gap's own use".
- Section 7's two inferred assumptions are settled by the implementation
  and its tests and are dropped.
- `spec/verify.md` §7.4, `spec/model.md` §8 (section 16), `spec/harness.md`
  (the sentence quoted in section 9) and the stored result's fields in
  `spec/edits.md` change with the code.

## 11. Not verified by reading

- That every overlay the transform commands write carries spans. If one
  does not, its files are whole-file spans and row 38's limit applies.
- That both surfaces know the named gaps before they schedule verify jobs,
  so the job flag can be set. `check.rs` calls `report.allowances` after
  the map pass; the order in `verify_cmd.rs` was not traced.
- That a front-end run stopped after preprocessing gives the same record.
  Kiln's documentation of `Fate::Delivered` names the parser or `-E` as
  the client; the request asks Kiln to confirm.
- That Kiln has no mode in which the parser discards tokens unparsed, and
  no early end of a file with status OK. Found by search only; both are in
  the request's contract.
- The cost of the fates index and of the pre-image run per verify job.
- That a file with invalid UTF-8 in a comment still parses with status OK
  (row 36).
- That edits generated by a rename stay covered on the corpus. By
  construction the observer that claimed an edit compiled its token in the
  pre image; that it compiles the written token in the post image is the
  usual case and is to be measured.
