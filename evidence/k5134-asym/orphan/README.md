# Off-chain friend head leaves orphaned expressions

This source contains an unqualified friend in a class template. There is no
qualified alternative. It is a reduced copy of Slip's
`equal/_/friend-head-constraint-requires-fn` fixture. Clang 19 accepts it.

The same source passed through the Slip reach audit at Kiln `9ab0b8f27`
with zero unaccounted expressions. At `231d42a34` the audit finds three
orphaned `BinaryOperator` nodes at the friend head's `a + b`. Their expression
indices are 9, 14 and 19. The namespace declaration still holds its own
separately written constraint. `../digest.rs` generates these audit outputs.
The second parse only changes line numbers because `QUALIFIED` has no use
in this file.

The hosted test at the isolated WP-5134 pin `9381a942d` reports the same
three orphaned copies per side. The test expects the audit to account for
these expressions. They should either remain reachable from their recorded
written declaration or have producer evidence that they are unused copies.

`return-sfinae.cpp` is a second Clang-clean example of the same reach
failure. It has no includes. The dependent `is_char<T>::value` in a
friend's return type produces three orphaned `DependentScopeDeclRefExpr`
copies at the new pin and zero at the control pin. The independent
`reach_stdlib_units` failure has 12 nodes of this kind at SFINAE return
types of the paired `streambuf` and `streambuf_iterator.h` friends.
