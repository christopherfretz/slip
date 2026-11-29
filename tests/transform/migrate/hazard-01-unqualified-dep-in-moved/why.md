03 §7 hazard 1, 09 §6.2 R4: unqualified use inside moved code of a
dependency entity in `legacy` (previously found through enclosing `legacy`) must
be qualified to `legacy::Dep`.
Pre-image: read-only `legacy::Dep { int v; }`; owned `legacy::f()` using `Dep`.
Post-image: `f()` moves to `acme` and qualifies `legacy::Dep` (R4).
Wrong edit: leaving `Dep` unqualified in `acme::f()` fails to compile.
