09 §4 S1, §5.3: a declaration whose name token is spelled in a read-only macro
body is a dependency entity (S1) and stays, wrapped as a whole macro invocation
at tier 0.
Pre-image: `dep/macros.h` defines `DEP_DEFINE_GETTER(V)` spelling `dep_val`;
`a.cpp` expands it inside `namespace legacy` between two movers.
Post-image: `m1` and `m2` move to `acme`; `DEP_DEFINE_GETTER(42)` is wrapped in
`legacy` without touching the macro. Wrong edit: leaving `DEP_DEFINE_GETTER(42)`
in `acme` breaks `static_assert(legacy::dep_val() == 42)`.
