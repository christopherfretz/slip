# q2: unqualified call of an overloaded function

Rule: `legacy` to `acme`. Policy: `legacy::Keep` stays; both `mask`
overloads move.

`Keep::m` calls `mask(v)` unqualified (a.h+222). Expected: `acme::mask(v)`
or `::acme::mask(v)`. Both overloads move together, so the qualified lookup
finds the same overload set the unqualified call had.

Seen (`with_split_segments`): `kiln_qualifier_unstable`. Kiln:
`check_after_found_set`. The expected set is the selected overload only
(`[mask(unsigned long)]`); the found set after the edit is both overloads,
so they differ.

Slice shape: `isShiftedMask_64(U.VAL)` and `SignExtend64(...)` in APInt.h
inline bodies (MathExtras.h declares two overloads of each).

Request: compare against the lookup set the written name had, not only the
selected declaration, or accept an after-set equal to it.

Round 2 also shows q4: once round 1 pins one overload, `legacy::mask(1, i)`
in `main` reaches overloads with different owners.
