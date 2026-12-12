# Group 4a: a moved name whose landing is stringized

Rule: `--from legacy --to acme`. Nothing stays; `legacy::x` moves.

`EXPECT_TRUE(legacy::x)` expands to `report((legacy::x), "legacy::x")`: the
argument lands once as an expression and once stringized (`#c`). The gtest
macros (`ASSERT_EQ`, `EXPECT_EQ`, `EXPECT_TRUE`) do this in every LLVM unit
test.

Expected (as before WP-405): the argument respelled `EXPECT_TRUE(acme::x)`.
The string changes with it; Slip's tier-1 overlay (WP-366, G-str) proves the
changed string to verify, so a stringized landing is no reason to keep the
written name.

Seen (Kiln at the -161 pin, 8842b9f30): `legacy::x` (a.cpp+142..151) refused
`LandingStringized` in `RequalSession::with_retained_openings`, noted
`kiln_landing_stringized@with_retained_openings`.

Request: answer the respelling of a name whose landing is stringized (the
expression landing decides; the stringized copy is the client's to prove), or
give the client a form of the query that ignores the stringized copy.

Kiln WP-5137 (K-6, at a3e1ff69e) is about plain replacement-list tokens that
name a namespace opening (`namespace llvm {` inside a macro): their fates are
delivered copies, and a copy that names an opening is learned from the
declaration at the delivered location. It does not cover this: here the token
is a macro argument at the invocation, written in the file, and the refusal is
about its stringized second landing.
