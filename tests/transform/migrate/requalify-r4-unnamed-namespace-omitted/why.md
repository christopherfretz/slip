09 §6.2 R4: the path written by R4 names named, non-inline namespaces only;
an unnamed namespace on `E`'s path is omitted because its members are visible
through its parent.
Pre-image: read-only `dep/dep.h` declares `dep_u == 7` inside `legacy::(anon)`
(stays, S1); moved `legacy::f()` reads `dep_u` unqualified.
Post-image: `dep_u` becomes `legacy::dep_u` (unnamed namespace omitted).
Wrong edit: leaving `dep_u` unqualified in `namespace acme` fails to compile.
