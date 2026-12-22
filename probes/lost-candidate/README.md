# A candidate that loses anyway disappears from the lookup set

One translation unit `src/json.cpp`; `src/dep/` is a read-only dependency
that stays in `llvm`. Root migration `llvm` to `mason`, ordinary driver:

    slip migrate run --from llvm --to mason --db <db> --owned src --readonly src/dep ...
    slip parse ...; slip verify --round 1 ... (image = src with final.patch applied)

`final.patch` is what the run writes. `quote` moves to `mason::json`.

Before: the unqualified `OS << C` (C is `unsigned char`) finds, by ordinary
lookup in the enclosing `llvm::json`, the dependency's
`operator<<(raw_ostream &, const Value &)`. It is a candidate (viable through
`Value(T)` with T = unsigned char) that loses to the member
`raw_ostream::operator<<(unsigned char)`.

After: `quote` is in `mason::json`; neither ordinary lookup nor
argument-dependent lookup (associated namespace `llvm`) finds that operator.
The chosen function is the same member.

Verify today: `not_verified`, not waived `r1 derived_changed` 5 keys:

- `derived_changed holder/differs` 1: bindings in deduction of
  `std::__detail::__or_fn(int)<std::is_integral<unsigned char>, std::is_floating_point<unsigned char>>`
- `derived_changed no_pair` 1
- `derived_changed operands` 2: `std::__enable_if_t::<operands>`, `std::enable_if_t::<operands>`
- `derived_changed outer/unproven` 1: bindings in alias `std::__enable_if_t<false, void>`
- one-sided derived, only before: 58 (for example
  `llvm::json::Value::Value<unsigned char, void, void, void>(unsigned char)`,
  `llvm::json::is_uint_64_bit_v<unsigned char>`)
- `derived_indeterminate` 2 (deduction of `Value::Value(T)<unsigned char>`)

Same result with the front end before and after the route-set change.
