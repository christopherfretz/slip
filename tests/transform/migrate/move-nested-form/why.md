09 §5.1 M1, §8: a C++17 nested-form namespace opening `namespace legacy::a::b {`
with no stayer renames only the root token `legacy` to `acme`.
Pre-image: `namespace legacy::a::b` defines `f()`.
Post-image: `namespace acme::a::b` defines `f()` and `legacy::a::b::f()` is
respelled to `acme::a::b::f()` (R3). Wrong edit: replacing the whole header or
leaving `legacy` breaks `static_assert(acme::a::b::f() == 2)`.
