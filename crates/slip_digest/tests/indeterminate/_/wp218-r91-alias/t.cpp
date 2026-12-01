#include "side.h"
// std: c++20
// WP-218 review, SF-2 (ledger row 48: the alias guide's condition made
// non-dependent has no row): side B adds a non-template
// operator== that ADL prefers in the alias guide's explicit-specifier; the
// result is the same (false) but clang 19 calls lib::operator==(A, A) on
// side B and the template's specialization on side A (-ast-dump). Before
// WP-218 the TU was refused (walk::refuse_k6_tu). Side A is indeterminate
// only through the unrelated cause `kiln/template-head-spec-rows`
// (`operands::TEMPLATE_HEAD`): if that cause is retired while row 48 is
// open, this test turns red, and the alias guide's operand unit must not
// become equal-able before Kiln records the row.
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
