# q7: rooted spelling after an `if` condition's `)` or placement-new's `)`

Rule: `legacy` to `acme`. Policy: `legacy::Code`, `legacy::ping` and
`legacy::Base` stay; `User` moves.

As in q6, `Base::legacy` hides the relative form inside `User`, which
leaves only the rooted form.

Expected: `if (b) ::legacy::ping();` (a.h+306) and
`new (buf) ::legacy::Code{1}` (a.h+338). Both are well-formed.

Seen (`with_split_segments`): `kiln_qualifier_glues` on both. Kiln:
`check_root_boundary`. The `)` before the added `::` is not in
`cast_operand_boundaries`, and every other `)` (with `>` and `>>`) is
refused, because `decltype(x)::` would attach.

Slice shape: `if (cond) outs() << ...`, `if (...)
Option::printEnumValHelpStr(...)`, `if (ec) report_fatal_error(...)`.

Request: accept a leading `::` after the `)` that closes an `if`, `while`,
`for` or `switch` condition, and after a placement-new's argument list
(the same proof as the cast boundaries).
