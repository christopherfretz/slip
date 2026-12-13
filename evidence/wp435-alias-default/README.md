# Dependent alias arguments at Clang compatibility 19

The header-free fixture compiles with `clang++-19 -std=c++20 -fsyntax-only repro.cpp`.
The attached inspection uses Slip `3948c6d49` and Kiln `9ab0b8f27` at
`-fclang-compat=19`.

The definition-time `visit_t` substitution is complete. Its as-built root
records `get_t<first, Vs>` with the written reference to `first`. The
`SubstTemplateTypeParm` for `get_t` parameter 3 in that expansion has a
bare canonical replacement type `QualType(169)`. This contains `Alt`'s
converted value. A direct `DefaultArg` delegation for `get_t` parameter 3
has a sugared root whose canonical form is that same type, and its
`Alt` template-id carries the expression which was converted to the value.

The alias site’s `TypeContext::alias_converted` gives two entries, the
canonical written list. The delegated key’s three prior arguments start
with the converted integral value and include the earlier
`decltype` default. Consequently the site cannot name the exact
delegation identity by template, argument prefix and parameter position.
Matching only a parameter index and equal canonical result can confuse
two uses with different equal-valued references.

Could Kiln expose the exact converted list for this dependent alias site,
or a typed link from the substituted default position to its `DefaultArg`
key? At this pin `Sema::alias_spec_type` records the converted list only
for non-dependent aliases. The decltype itself already has a
`Spelling::Written` answer through WP-5118.

To run the inspection, build `slip_digest` on the named pin with
`cargo build -p slip_digest`. Compile `inspect.rs` as a Rust 2024 binary
using the build's `target/debug/deps` as a dependency search path and its
`libslip_digest`, `libslip_kiln` and `libslip_model` rlibs as
`--extern` arguments. Run the resulting executable with the fixture's
path as its single argument.
