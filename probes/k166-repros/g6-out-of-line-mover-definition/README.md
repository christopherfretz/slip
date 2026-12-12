# Group 6: the out-of-line definition of a mover in a split namespace

Rule: `--from legacy --to acme`. Policy: `legacy::initializeDomPass` stays; the
rest moves, so the opening in `h.h` is split (`moving` goes to the moved side).

`dom.cpp` defines the mover outside every opening:

    int legacy::moving() { return 0; }

Expected: the declarator `legacy::moving` (dom.cpp+69..83) respelled
`acme::moving` (or `::acme::moving`), matching its declaration on the moved
side of `h.h`.

Seen (Kiln at 8842b9f30, `RequalSession::with_split_segments`): every
projected form of the declarator is refused `QualifierUnstable` (as written,
relative and rooted, 1 component). Slip reports
`kiln_qualifier_unstable@with_split_segments`. By its documentation,
`projected_owner` gives that reason when the entity's declarations project to
more than one namespace. Here the declaration in the split opening moves, and
the qualified definition at file scope does not follow it.

Slip's interim in-place query (`respell_out_of_line_in_place`) applies to
whole-opening renames, not split ones, so it has no answer here
(`in_place_openings_unknown`).

Not a Slip spelling choice: an out-of-line definition has to name its
namespace, and every form Slip can offer depends on the entity's projected
owner, which Kiln refuses. Moving the definition into an opening would be a
different edit, not a spelling.

Request: in a split session, project a namespace-scope redeclaration outside
every opening (a qualified declarator-id) with the entity's other declarations,
and certify its declarator respelling. Alternatively, say what the client must
pass, such as a placement, for that redeclaration to project.

Same shape in the WP-398 render tests (`wp398_pasted`, `written`).
