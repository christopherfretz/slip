#include "side.h"
// std: c++20
// WP-218 review (ledger row 48's control, no alias template): side B adds a
// non-template operator== that ADL prefers in the user guide's
// explicit-specifier; the
// result is the same (false) but clang 19 calls lib::operator==(A, A) on
// side B and the template's specialization on side A (-ast-dump). Before
// WP-218 the TU was refused (walk::refuse_k6_tu).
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

G2 g2 = {1, lib::A{}};
