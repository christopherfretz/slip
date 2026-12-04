#include "side.h"
// std: c++20
// WP-218 review, SF-2 (ledger row 78: the alias guide's condition made
// non-dependent has no row): side B adds a non-template
// operator== that ADL prefers in the alias guide's explicit-specifier; the
// result is the same (false) but clang 19 calls lib::operator==(A, A) on
// side B and the template's specialization on side A (-ast-dump; re-checked
// with clang++-19 by WP-270). Before WP-218 the TU was refused
// (walk::refuse_k6_tu). Since WP-4189 Kiln records the resolved lookup on
// the written alias template (Kiln `spec/ast.md` §18.9.2), so
// `GA2::<operands>` holds it and differs. WP-231's G1 also made the TU
// indeterminate at `<order>` until its merge round deleted G1 (and row 78)
// with Kiln WP-4189's rows on the pin.
namespace lib {
struct A {};
template <class T> constexpr int pick(T) { return 1; }
template <class T> constexpr bool operator==(T, T) { return pick(T{}) == 2; }
#ifdef B
constexpr bool operator==(A, A) { return false; }
#endif
}
template <class U, class V> struct G2 { constexpr G2(U, V) {} };
template <class U, class V> explicit(V{} == V{}) G2(U, V) -> G2<U, V>;
template <class U> using GA2 = G2<U, lib::A>;
GA2 g2 = {1, lib::A{}};
