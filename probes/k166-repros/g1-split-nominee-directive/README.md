# Group 1: a directive whose nominee is split, written relative to another directive

Rule: `--from legacy --to acme`. `src/dep/` is read-only (it stays); the rest is owned.

`using namespace sys;` finds `legacy::sys` through `using namespace legacy;`.
`legacy` and `legacy::sys` each keep a part (`dep/keep.h`) and lose a part
(`own.h`'s movers), so the plan pairs both directives (WP-351):

    using namespace legacy; using namespace ::acme;
    using namespace ::legacy::sys; using namespace ::acme::sys;

Expected: the follower's nominee `sys` (a.cpp+57..60) certified as
`::legacy::sys` (its retained part; the added `using namespace ::acme::sys;`
carries the moved part), and every use in `user()` kept as written.

Seen (Kiln at the -161 pin, 8842b9f30): `respell_admissible_projected` on the
directive's row refuses both the written form and the rooted one:

- round 1: `QualifierUnstable` in `RequalSession::with_retained_openings`
  (the openings renamed, the two pairs passed as added directives);
- round 2: `QualifierUnstable` in `RequalSession::with_split_segments`.

The written `sys` is ambiguous in the projection (`legacy::sys` and
`acme::sys` both found through the paired directives), so refusing it is right.
The rooted form, a spelling of the nominee's retained part, is the question.
WP-5136 (K-1) covers a nominee the split renames whole; this nominee keeps a
part on the `Retained` side, so its earlier check applies. Request: certify the
rooted retained-part spelling of a split nominee when the added directives at
the same position nominate the moved part, or say what the client must pass for
the projection to read the directive as respelled.

Same shape in the lib/Support corpus: `CommandLine.cpp`, `Process.cpp`
(`using namespace llvm; using namespace sys;`).
