# Group 3: Kiln refuses the whole split session, so every spelling in the unit refuses

Rule: `--from legacy --to acme`. Policy: `legacy::R` stays (with its members,
its nested class and its hidden friend, which have no text of their own:
WP-389); `m` moves.

Expected (as before WP-405): one round, refusal-free, `m` moved and written

    int m() { ::legacy::R<int> r; return g(r) + ::legacy::R<int>::h + r.f() + ::legacy::R<int>::I::k + ::legacy::R<int>::e0; }

and `u()` written `legacy::R<long>::h + acme::m()`.

Seen (Kiln at the -161 pin, 8842b9f30): the plan wraps the stayers out of the
renamed opening, so Slip builds `RequalSession::with_split_segments`
(`Projection::from_plan`) and Kiln refuses to build it with `NoEvidence`. Every
spelling question in the unit then has no session and refuses with that reason:
each `R` in `m()` (a.cpp+293, +317, +337, +352) and `legacy::m` in `u()`
(a.cpp+439..448), noted `kiln_no_evidence@with_split_segments:refused`.

Request: refuse per opening or per spelling, not the whole session. A
segment, opening or member Kiln has no evidence for should refuse the
questions whose answer depends on it (or name the opening, so the client pins
that opening's unit), and leave the rest of the unit answerable. Today one
uncertain place costs every spelling in the translation unit, and the refusal
names no site the client can pin.

The same refusal covers the WP-389 directive-holder shapes (an opening held
by a macro, `GRT`) and the WP-387 family-split shape in Slip's tests.
