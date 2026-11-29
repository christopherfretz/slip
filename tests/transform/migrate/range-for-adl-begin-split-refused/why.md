09 §6.2 R6c: range-based `for` finds non-member `begin`/`end` by ADL only;
when `Range` moves to `acme` while read-only `legacy::begin`/`end` stay in
`legacy`, ADL loses them and R6c refuses `implicit_split` at the `for` construct.
Pre-image: read-only `legacy::begin`/`end` templates; owned `legacy::Range`;
global `for (int x : r)`.
Expected refusal: `refuse(implicit_split)` at `a.cpp:10:3` pinning `legacy::Range`.
Wrong edit: moving `Range` to `acme` fails to compile (`no viable 'begin'`).
