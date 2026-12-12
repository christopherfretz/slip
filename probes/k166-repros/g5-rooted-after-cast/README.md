# Group 5: a rooted spelling after a C-style cast's `)`

Rule: `--from legacy --to acme`. Policy: `legacy::support::endian::read` and
`legacy::msgpack::Reader` stay; the rest moves, so `legacy::support` and
`legacy::msgpack` are split.

`r.cpp` reaches `endian::read` through `using namespace legacy::support;`, and
writes its second use after a cast:

    int Reader::read() { return endian::other() + (int)endian::read<char, Endianness>(Current); }

Expected: `endian::read` (r.cpp+148..160) certified in some form. The
retained entity keeps its name, so `endian::read` as written, or
`legacy::support::endian::read`, or `::legacy::support::endian::read`.

Seen (Kiln at 8842b9f30, `RequalSession::with_split_segments`), every form
Slip offers is refused:

- as written (`respell_admissible`, 0 components, TU target): `NoEvidence`;
- relative (`respell_admissible_projected`, 1 component, unrooted): `NoEvidence`;
- rooted (the same, rooted): `QualifierGlues`.

Slip reports the rooted form's reason: `kiln_qualifier_glues@with_split_segments`.
The first use, `endian::other()` (after `+ `), gets the same two `NoEvidence`
answers, but its rooted form is certified, so only the use after the cast is
refused.

What it glues to: the `)` that closes the cast `(int)`. `check_root_boundary`
refuses a leading `::` after `)` because `decltype(x)::` would attach it. After
the `)` of a C-style cast's type-id, `(int)::acme::f()` still parses as the cast
of a rooted name.

Not a Slip spelling choice: Slip offers all three forms and Kiln certifies none.
Writing the sources fully qualified, with no directives (`int
legacy::msgpack::Reader::read()`, `legacy::support::endian::read<...>`), takes
the glue away: the relative forms are certified. So the unrooted `NoEvidence`
answers come from the directives. `using namespace msgpack;` (r.cpp+88..95)
is refused `QualifierUnstable` in the same round (group 1, Kiln WP-5160).

Requests:

1. Accept a leading `::` after the `)` of a C-style cast's parenthesized
   type-id.
2. Say whether the unrooted `NoEvidence` answers through
   `using namespace legacy::support;` belong to WP-5160 (a split nominee) or
   WP-5162 (refusal per opening or per spelling). With either one fixed, the
   relative form needs no root.

Same shape in the WP-398 render tests (`wp398_dependent`, `paired_nominee`),
modeled on lib/Support's `MsgPackReader.cpp`.
