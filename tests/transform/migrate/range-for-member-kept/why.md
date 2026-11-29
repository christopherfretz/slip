09 §6.2 R6c: a range-based `for` whose chosen `begin`/`end` are member
functions of the range class is kept untouched when the class moves.
Pre-image: owned `legacy::Range` with member `begin()` and `end()`; global
`for (int x : r)` summing `{1, 2}`.
Post-image: `Range` moves to `acme::Range`, range-for stays unchanged.
Wrong edit: refusing a member-based range-for as `implicit_split`.
