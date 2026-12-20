# Declared sites that nest, and writes that are composed

Design for Rule S and site-scoped direct holders (`spec/verify.md` §4.5, §2.2; work-package
documents WP-291 and WP-470). Slip commit read: `f3220c61a`. Paths are repo-relative.

## 1. Decision

1. A declared place is judged on **its own write**: the replacements inside it that no valid
   declared place nested in it accounts for. Writes of nested declared places may lie inside
   it; a replacement of exactly its range that belongs to another atomic group carries it and
   is not its write.
2. **Per tree, only the outermost held sites are holes.** An inner site lies inside the hole
   and is not located. A place that a foreign replacement carries has no post-image place and
   is never a hole.
3. **An invalid place refuses the observers of its file, not the run.** No hole is ever made
   from an invalid place, in any tree.

No Kiln record is needed: everything is read from the edit set, the overlay and the written
extents the trees already use.

## 2. The evidence, and what is wrong today

An argument-swap transform over `joinErrors` on the corpus closure refuses every command that
holds a declared site with `unmappable_place`, because one test file holds
`joinErrors(joinErrors(a, b), c)`. The outer place has the group {callee, first argument,
second argument}; the inner place is exactly the outer's first argument and has its own group
of three edits properly inside it. In `crates/slip_cli/src/verify_sites.rs`, `atomic_place`
requires every replacement that intersects a place to belong to one group, so both places
fail (the inner one holds its own group and the outer's edit of exactly its range); and
`sites()` answers `Sites::default()` on any failing place, so one nest voids every site of the
run (`crates/slip_cli/src/verify_job.rs`, about lines 297-366).

What the edits mean (`spec/edits.md` §7.1, "What the edits mean"): the edits of a file are
disjoint or nested; the text of a range is its bytes with every edit properly inside it
applied; an edit of exactly a copied range is not applied to the copy; an edit inside another
edit's range is not applied at its own place and appears wherever a copy carries it. The
overlay has one span per outermost edit. An `Exempt` entry is `(key, place, in_force)`
(§6.2) and names no group, so the link from a place to its write must be derived.

## 3. The rule

**Candidates.** As today: in-force `changed` entries whose key the run declares changed, in a
file the overlay holds with the same pre-image. Two candidate places that overlap without one
containing the other are both invalid.

**Validity of a place P** (computed once per run over the whole edit set, places in ascending
length, so children first; a child of P is a candidate place properly inside P with no
candidate place between them):

- (a) Every replacement that intersects P lies inside P or contains P. No insertion lies
  strictly inside P. Otherwise P is invalid.
- (b) If there is a replacement inside P and all of them belong to one atomic group, P is
  valid and its own write `W(P)` is all of them. This is today's rule, unchanged. With none, P
  is invalid.
- (c) Otherwise let `Rest(P)` be the replacements inside P minus `Acc(Q)` of each **valid**
  child Q, and let `e` be the replacement of exactly P's range, if it is in `Rest(P)`.
  If `Rest(P)` is only `e`, `W(P)` is `e`. Otherwise `Rest(P)` without `e` must be non-empty
  and lie in one atomic group G; then `W(P)` is that set, plus `e` when `e` is in G. If `e`
  exists and is not in G, `e` **carries** P. Anything else is invalid.
- (d) `Acc(P)` is every replacement inside P except a carrying `e`. The carrying edit stays in
  the parent's `Rest` and must belong to the parent's own group.

An ungrouped edit is a group of its own (`spec/edits.md` §5.5). An invalid child contributes
no `Acc`, so its edits fall into the parent's `Rest` and, unless they share the parent's
group, make the parent invalid: invalidity spreads outwards and never inwards.

**Carried.** P is carried when some replacement whose range contains P is not in `W(P)`. Its
text is replaced at its own position and appears where copies put it: zero, one or several
times. Carried is closed downwards.

**Places in the two images.** The pre-image place is P. The write span given to the tree's
minimality test is the hull of `W(P)` only: nested writes and carriers do not enter it, so a
place whose own write fits a smaller written node is still refused when a nested site happens
to stretch to its far end. For a valid place that is not carried, the post-image place is
`map_place(P)` as today (its replacement image through the overlay's spans; no result makes P
invalid). A carried place has no post-image place. The post side's write span stays the whole
mapped place.

**Holes.** A tree holds the valid sites inside its root bounds (`held_sites` in
`crates/slip_digest/src/tree/site.rs`). Its holes are the **maximal** held sites: a held site
properly inside another held site is dropped there, before `restrict_direct`. "Outermost" is
therefore per tree, not per key and not per run: the unit of a lambda that holds only the
inner site has the inner site as its hole, while the enclosing function's unit, which holds
both, has the outer one. If a maximal held site is carried, the side is refused with the new
reason `carried_place`. Exact node, minimality, alignment, the place condition and the
reported site rows apply to holes only. Both images must give the same maximal sites.

**What must hold of every write inside a hole.** It is in the hole's own write or in `Acc` of
a valid declared place nested in it. That is (b) and (c); nothing else rides in a hole.

**A moved inner site in the unit of a key that holds only it.** It is carried, so that key is
refused `carried_place` and its finding stays. The enclosing key is unaffected.

## 4. Why this is sound

- A hole hides exactly a declared place in the pre-image and its replacement image in the
  post-image; everything else in the unit is compared. Dropping inner holes compares no less:
  the inner place is inside the outer hole on both sides.
- The outer hole is granted by the outer place's own write alone (one atomic group, minimal).
  Every other edit inside it is the write of a declared, in-force place of a declared key. An
  undeclared edit is in nobody's `Acc`, lands in some `Rest`, and breaks the one-group test.
- The equal-range ambiguity (is the edit of exactly P's range P's whole write, or a carrier?)
  is resolved against acceptance: it is P's write only when it is alone or shares P's group.
  Read as a carrier, it must be absorbed by the parent's own group or the parent is invalid.
- A carried place never becomes a hole, so the wrong answer `map_place` would give for it
  (the slot that now holds other text) is never used. Its edits land outside its own image;
  there they are inside an enclosing declared hole or compared in full.

**What stays refused.** A carried site in a tree with no enclosing hole (a lambda, or a generic
lambda's specialisation, moved by the outer write): accepting it needs the post-image position
of moved text and a map back for the locals around it, which the overlay's outermost spans do
not give. If the corpus needs it, the answer is a list of carried runs written by apply into
the overlay, a format change, not a Kiln record. Also refused: an undeclared edit inside a
place, an interior insertion, an edit that crosses a place's end, a place with no write of its
own, places that cross, and an outer place whose own write is not minimal.

## 5. The scope of a refusal

Kept run-wide (there are no sites at all): no overlay, an edit set that is missing, does not
match its content id or does not parse, a non-empty rule table, or a declared key with no
in-force entry.

Everything else is per place. An invalid place is no site. In addition, **an observer whose
pre-image or post-image digests have a group for the file of an invalid place is never
accepted**: with equal sums, or whenever its tier would be verified or by outcome, it is
unverifiable with reason `unmappable_place`; with concrete findings it is refused as today,
with those findings. This replaces the two special cases in `verify_job.rs` (equal sums; only
`derived_indeterminate` findings). The file is used because the shard's groups are by file and
its unit list is optional; every unit of a key that owns the place, and every specialisation of
a pattern that holds it, lives in an observer of that file, so this is the keys the place
touches, read without a parse.

Fail-closed argument for not voiding the run:

1. No tree gets a hole from an invalid place, so every byte of it is compared in every unit.
2. The validity of a place reads only the edits inside or around it and the places nested in
   it. An invalid place elsewhere cannot make it valid; a nested one makes it invalid.
3. Exact node, minimality for `W(P)`, alignment and flat equality are checked per key and tree.
4. The observer rule covers the cases with no concrete finding.
5. A hand-built shifted place has a crossing edit or no write: invalid, then 4. A widened place
   is valid here and fails minimality in the tree (`unaligned`); widened over a second group it
   fails (c).

Narrower than this (only the place, no observer rule) would let an observer with equal sums
clear an invalid declaration, which `spec/verify.md` §4.5 already forbids.

## 6. Where it changes

`crates/slip_cli/src/verify_sites.rs`: `atomic_place` becomes one pass over the edit set (valid
or invalid, the hull of `W(P)`, carried) and `sites()` no longer answers `Sites::default()` for
a place. `crates/slip_digest/src/tree/site.rs`: `held_sites` keeps maximal sites and reports a
carried one. `crates/slip_cli/src/verify_job.rs`: the observer rule of §5. `spec/verify.md`
§4.5 "The sites": the sentences on one atomic write and on a missing or invalid place are
replaced by §3 and §5; counter reason `carried_place` is added.

## 7. Test matrix

Permanent tests in `crates/slip_cli/tests/transform_map.rs`; edit sets from the swap transform
unless marked hand-built. Each accepted row has a twin whose images differ outside the
outermost place (an overload switched beside it), refused `holed_differs`.

| # | Shape | Expected |
|---|---|---|
| 1 | `f(f(a, b), c)`, both declared, one key | accepted, one site row (the outer) |
| 2 | `f(f(a, b), f(c, d))` | accepted, one site row |
| 3 | three levels, `f(f(f(a, b), c), d)` | accepted, one site row |
| 4 | siblings in one full-expression with no enclosing site, `g(f(a, b), f(c, d))` | accepted, two rows; twin changed between them refused |
| 5 | inner site in a lambda that is an argument the outer write moves | `carried_place` for the lambda's key |
| 6 | as 5, outer write swaps two other arguments | accepted: the lambda's unit holed at the inner site, the function's at the outer |
| 7 | inner site in a generic lambda that is an argument; outer write moves it / does not | `carried_place` / `generic_lambda` |
| 8 | nested, both inside one function template; one specialisation | accepted, hole at the outer extent |
| 9 | hand-built: nest plus an undeclared edit inside the outer place, outside the inner | `unmappable_place` |
| 10 | hand-built: the undeclared edit inside the inner place | `unmappable_place` |
| 11 | hand-built: `f(x, y, f(a, b))`, outer write swaps `x` and `y`; an undeclared edit of exactly the inner place's range, grouped with an edit outside the outer place | `unmappable_place` |
| 12 | hand-built: outer write `[copy(a), copy(a)]` over a range holding the inner site | function accepted through the outer hole; a key holding only the inner site `carried_place` |
| 13 | hand-built: outer write replaces the range holding the inner site without copying it | pin what the edit-set reader says (`buried`); past the reader, as 12 |
| 14 | hand-built: outer place's own write is the callee only, nested site is the last argument | `unaligned` (not minimal) |
| 15 | hand-built: two declared places that cross | `unmappable_place` |
| 16 | nest under one atomic group (an indivisible request) | accepted, as today |
| 17 | an insertion strictly inside the inner place | `unmappable_place` |
| 18 | a shifted place in file A; a valid site in file B; observers of B only, of A and B, and of A with equal sums | accepted; refused; unverifiable `unmappable_place` |
| 19 | outer place widened to its parentheses around a nest | `unaligned` |

Rows 5 and 6 assume a place inside a lambda body is owned by the lambda's own key. If the edit
set gives it to the enclosing function's key, both rows are row 1's shape and are accepted; pin
which holds.

Mutants, each with the row that must kill it:

| Mutant | Killed by |
|---|---|
| every held site is a hole (no maximal filter) | 1 |
| an edit of exactly the place's range in another group counts as the place's write | 1 |
| `Acc` of an invalid child is subtracted | 10 |
| a carrying edit is dropped from the parent's `Rest` | 11 |
| a carried place is mapped with `map_place` and holed | 5, 12 |
| the write span is the hull of every edit inside the place | 14 |
| the crossing test of (a) removed | the existing shifted-place test of WP-470 |
| the crossing test between places removed | 15 |
| an invalid place voids the run | 18, observers of B |
| an invalid place blocks no observer | 18, equal sums |

## 8. Stop rule

Stop and return to this document, rather than patch, if a review shows: a wrong acceptance
with an edit inside a hole that is in no declared place's write; an accepted key whose hole is
a carried place; or a corpus transform whose nests are mostly of row 5's kind, which means the
carried-runs overlay is needed and no rule over outermost spans will do.
