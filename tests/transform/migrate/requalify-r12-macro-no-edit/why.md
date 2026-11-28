09 §5.1 M1, §6.2 R12, R2(a), R3: a crossing name whose qualifier (`NS`, macro
body) and identifier (`dep`, file token) lie at different tiers is silent — not
refused `crossing` — whenever R2(a) says it needs no edit.
Pre-image: read-only `legacy::dep == 7` (stays); owned `legacy::mine == 2`
(moves); `#define NS legacy::`; `g()` returns `NS dep + legacy::mine`.
Post-image: `mine` moves to `acme`, `legacy::mine` becomes `acme::mine` (R3),
and `NS dep` is untouched (`state verified`).
Wrong edit: refusing `NS dep` as `crossing` or rewriting `NS` breaks `NS dep`.
