# WP-545 design: allowances for unparsed observers

Status: design for the next round of the WP-545 pull request. It replaces the
coverage rule of the branch head 389423544. Items marked *(inferred)* were not
verified in code and are to be checked first.

## 1. What the rule is at the branch head

Shared core (`slip_verify/src/run/coverage.rs`, `MapCoverage::observe` /
`parsed_post` / `finish`):

- Predicate: `parsed(shard)` is `outcome.status == Ok`, applied per shard.
- Overlay form: a changed input is an overlay file with `pre != post`, matched
  to a reader's recorded input paths by `overlay.find(path)`: path only. A
  map-Ok reader puts every changed path from its map inputs into `parsed`; its
  post inputs count only if the post is Ok. A gap puts its map reads, any post
  reads and its main into `gaps`.
- Tree form: a map-Ok reader puts all its map inputs into `parsed`. A gap's
  changed inputs are the differences between its own two input tables
  (`tree_changes`).
- Decision (`finish`): a gap loses its allowance when one of its changed paths
  is its own main or is not in `parsed`; that sets `blocked_edit`, which gives
  `not_verified`.

Check surface (`check.rs`): `map_pass` calls `observe(.., Overlay { post: None })`
and `fold_verify_observers` later calls `parsed_post`. Identity
(`Identities::of`, a live `stat` giving device and inode) is used only to
choose jobs, never for coverage. Standalone surface (`verify_cmd.rs`): calls
`observe` with the post shard, then `gap_post`; it uses no identity at all.

Holes in that rule, all one class (an allowance hides an edit):

- The hard-link alias is one instance of path-only matching.
- Coverage is per shard: a map read covers even when the same reader's post
  fails.
- Not yet filed: a post shard can be `Ok` with verdict `unverifiable` (a guard
  refused it) or with no verdict (state `failed`); `parsed()` still lets it
  cover.
- Not yet filed: a gap's input table is partial. A missing `#include` is fatal
  in the front end, as is the error limit. An edit to a header the gap never
  reached is invisible in both forms.

## 2. The rule

The premise "the gap did not read the edit" cannot be proven per gap, and no
front-end record would fix that: a gap is a file the front end cannot parse, so
what it would read under the production compiler is unknown past the first
error. **The rule therefore does not depend on what a gap read.**

Definitions (overlay form):

- **Changed input**: an overlay file with `pre != post`. Call the set C.
  Overlays create and remove nothing (`edits.md` §7.1), so C is closed.
- **Identity**: the path, plus (device, inode) from `stat`: the identity
  `edits.md` already uses.
- **Compared reader**: a reader whose report state is `verified` or
  `mismatch`, as assigned by `Report::add_at`. This implies map Ok, post Ok,
  this run's shard, a verdict against that map, and all guards passed.
- **Covered**: X in C is covered when some compared reader's POST input table
  has an entry with X's exact path and X's post size and content. Map reads
  never cover. Coverage is by exact path only: an alias reader is already
  refused by the worker ("another name of the overlay's"), so it is not
  compared.
- **U**: the uncovered members of C, plus any member of C that is a gap's main
  by path or by identity.

A gap's allowance is **usable** only when all of these hold:

- its main is named exactly and its map is `diagnosed` or `rejected`;
- the image is an overlay, or there is no image (a refused set);
- U is empty;
- its main and every member of C have an identity;
- its main is not in C by path or by identity.

Any uncovered edit withdraws every allowance, because it cannot be attributed
to a gap.

Acceptance: unchanged from the branch head, with every gap row needing a usable
allowance. A requested allowance withheld for an edit or identity reason gives
`not_verified` (`blocked_edit`).

Listing:

- `unparsed_allowed`: gaps with a usable allowance. The text "(these files
  were not edited and not checked)" is then provable for the mains.
- `unparsed`: all other gaps, with a named reason: `main_edited`,
  `uncovered_edit`, `no_identity`, `tree_image` or `not_named`.
- `unverified_by_unparsed`: U, whenever any gap row exists.
- `allowance_unused`: as today.

Per reader, not per shard, and stricter than "both parses Ok": the reader must
be compared. Acceptance has no reachable change from this (such a run is
already not accepted); it closes the path by construction for by-outcome
acceptance and `accepting_observers`. In the report, the edit is listed in U
and the gap shows `unparsed`. Delete the spec sentence "A successful map covers
its recorded inputs" and invert the test that pins it.

**Tree form (identity image included): an allowance is never usable.** The row
is `unparsed`, reason `tree_image`, verdict `incomplete`. C is not enumerable
from parse records, because an edited file no parse reached appears in no
table. This removes a capability the branch offers today. Restoring it needs C
from bytes (a walk of the mapped root pairs, or a pre-image manifest for the
identity image) as its own unit; a parse record cannot restore it.

## 3. One place

The rule moves into `Report`, keyed on the state the report itself assigns, so
both surfaces get it by calling the same `add` paths and cannot disagree.

`slip_verify/src/run/coverage.rs`:

- a pure `decide(gaps, named, changed, covered) -> Coverage`;
- `changed` is `None | Overlay { files, ids: path -> Option<FileId> } | Tree`.

`slip_verify/src/run.rs`:

- `Report::allowances(named, ids)`, called before the first add; separate from
  `Report::identities`, which changes `unchanged` decisions;
- `Report::add_gap(position, observer, main, status, diagnostic, post_parsed)`;
- in `add_at`, when the state is `Verified` or `Mismatch`, mark the covered
  indices from that verify shard's inputs;
- `coverage()` calls `decide` on demand; `verdict`, `run_wide_failure`,
  `acceptance` and the JSON all read it.

`slip_cli/src/transform/check.rs`: `map_pass` keeps only the gap rows;
`fold_verify_observers` calls `add_gap`; `scan`, `stored_result` and `conclude`
read `report.coverage()`; a refused set calls `decide(.., None, ..)`.

`slip_cli/src/verify_cmd.rs`: a gap goes to `add_gap`; everything else goes
through `add_observer` as today. Stat the overlay files and gap mains through
one shared helper: make `worker/post.rs::identity` `pub(crate)` and use it in
`check.rs` too.

`spec/verify.md` §7.4: replace the "Use the recorded reads…" paragraph with
section 2.

## 4. Front-end records

None are needed. Identity is the operating system's answer, already used in
`edits.md` §7.1 and §8.2. The design deliberately does not ask for a "closed
input table of a failed parse": it could not be sound against the production
compiler.

## 5. Test matrix

Unless marked, each row runs on both surfaces (check and standalone) and must
give identical `unverified_by_unparsed` and gap labels. Tree rows are
standalone only.

Overlay form:

1. Control, C empty (overlay entry with `post == pre`): accepted,
   `unparsed_allowed`. Exists: `wp545_tree_control_unchanged` (overlay arm).
2. Shared header edited, a compared reader reads it in post: accepted. Exists:
   `wp545_parsed_reader_covers…`, `zz_r4_map_read_control_post_parses`.
3. Edit read only by the gap, by path: `not_verified`, U = {only.h}. Exists:
   `zz_r4_gap_reads_edit_by_path_is_blocked`.
4. Same, through a hard link: `not_verified`, U = {only.h}. Exists:
   `zz_r4_…hard_link_is_not_accepted`; must also run on check.
5. Same, through a symlink: blocked. Exists: `zz_r4_…symlink_is_blocked`.
6. New: same through a `..` spelling in the `#include`, and through a
   case-folded spelling (skip where the volume does not fold): blocked.
7. New: the gap never reaches the include (`#include "missing.h"` first, then
   `only.h`): blocked, U = {only.h}.
8. New: an edited file no reader reads at all, with an allowed gap: blocked, U
   lists it.
9. Reader with map Ok and post failing is the only reader of the edit: U lists
   it and the gap is `unparsed`. Exists:
   `zz_r4_map_read_of_a_reader_whose_post_fails…`,
   `zz_r3_check_and_verify_agree_when_post_fails`, `zz_r3_failed_post_via_*`.
10. New (unit level, forged shards in `agreement.rs`): the reader's post is
    `Ok` but its verdict is `unverifiable`, absent or stale: no coverage.
11. New (unit level): the post input has the right path but the wrong content
    digest: no coverage.
12. New: an include removed by the edit, so the compared reader read X only in
    the map, and X is also edited: blocked.
13. Post-only read (a new include of an edited file) by a compared reader:
    covered. Exists: `wp545_check_post_only_read…`,
    `zz_r3_…agree_when_post_parses`.
14. The gap's main is edited, including when another configuration parses the
    same main: blocked, main in U. Exists: `wp545_changed_main_cannot_borrow…`.
15. New: the gap's main is a hard link of an edited header that a compared
    reader covers: blocked, `main_edited`.
16. New (unit level): identity lookup fails for a main or for a member of C:
    blocked, `no_identity`.
17. Two gaps, one U: both lose the allowance. Exists:
    `wp545_two_gaps_share…`; expectation updated.
18. Gap with map failing and post Ok (standalone only): the row stays a gap
    and covers nothing.
19. A named main whose map parses and whose post fails: `not_parsed`. Exists:
    `wp545_named_map_success_does_not_hide…`.

Tree form:

20. Identity or mapped tree, any shape (unchanged, edited, created, deleted):
    allowance withheld, `tree_image`, `incomplete`. The existing
    `wp545_tree_*`, `wp545_created_and_deleted…`, `wp545_identity_detects…`
    and `zz_r3_tree_*` tests stay as fixtures with flipped expectations.

Mutants a reviewer will try, and the row that kills each:

- cover from map inputs: 9 and 12;
- cover on `status == Ok`: 10;
- drop the content check: 11;
- cover by identity (an alias grants coverage): a unit variant of 4 with a
  forged alias reader;
- use gap reads to narrow U: 4, 7 and 8;
- drop the main identity check: 15;
- unknown identity treated as distinct: 16;
- honour an allowance in tree form: 20;
- per-gap instead of global withdrawal: 17.

Every `zz_r3` and `zz_r4` probe lands as a permanent non-`zz` test.

## 6. Delete rather than fix

- `ImageReads`, `MapCoverage::observe`, `parsed_post`, `gap_post`'s coverage
  role, `tree_changes`, the `gaps` / `parsed` / `unproven` maps, and
  `fn parsed`.
- All use of a gap's input tables.
- The spec text on tree comparison of gap inputs, and "A successful map
  covers…".
- The test `wp545_a_failed_post_keeps_its_valid_map_reads_but_adds_no_coverage`
  as written; replace it with rows 9 and 12.

## 7. Residual limits

- Identity is `stat` at verify time. A file reachable through a mount that
  reports another device is not seen as an alias. This matters only for a
  gap's main, because non-main inputs no longer depend on identity. A link
  made between map and verify is seen only as of verify.
- Drift is not detected under a gap: a file changed on disk since the map and
  read only by a gap goes unnoticed in overlay form; the claim is about the
  overlay's edits.
- Coverage means one compared reader saw the edit, not that every
  configuration did. The gap's own use of an edited, covered header is
  unchecked; that is the allowance itself.
- The rule is conservative: an edit that truly touches no gap but has no
  compared reader blocks all allowances.
- Tree-form allowances are gone until C can be enumerated from bytes.
- Two assumptions are inferred, not verified: overlay-origin post inputs carry
  the overlay path and post digest (from `model.md` §8.4; if not, row 2 fails
  closed, not open); the corpus harnesses use only the overlay form. Check
  both first and report before coding if either is false.
