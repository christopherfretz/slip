03 §7 hazard 12, 09 §9.2: an owned macro body whose tokens spell a whole
qualified name (`legacy::mine`, both qualifier and identifier at tier 2) is edited
at the macro definition when every expansion votes the same bytes (`acme::mine`).
Pre-image: `#define GET_MINE() legacy::mine` expanded in `f()` and `g()`.
Post-image: `#define GET_MINE() acme::mine`; both expansions resolve to `acme::mine`.
Wrong edit: leaving the macro definition untouched fails to compile.
