#include "side.h"
// WP-267 (WP-153 §8 `subst-two-entries`): two types exchanged between two
// entries of one slot; the slot's canonical type is `void` on both sides,
// so the unit must read the alias's written arguments (ruling 3).
namespace n {
#ifdef B
struct S { using t = long; };
struct S2 { using t = int; };
#else
struct S { using t = int; };
struct S2 { using t = long; };
#endif
}
template <class...> using void_t = void;
template <class L, class R, class = void> struct two { static const int v = 0; };
template <class L, class R>
struct two<L, R, void_t<typename L::t, typename R::t>> { static const int v = 1; };
static_assert(two<n::S, n::S2>::v == 1);
int u = two<n::S, n::S2>::v;
