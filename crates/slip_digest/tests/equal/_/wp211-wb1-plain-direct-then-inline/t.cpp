// std: c++20
#include "side.h"
// WP-211 follow-up (WB1 bug class; a fail-closed pin before WP-218): plain class S in N with direct
// N::peek declared before inline N::I::peek; clang++-19 gives both sides one meaning
// (both befriend direct N::peek by first-declared order).
// WP-218: equal from the pin `76435783a`. Kiln WP-3799/WP-3806/WP-3825
// fixed K-b, so the qualified friend's target is the entity clang binds and
// ledger row 7's guard (`resolved_friend_has_inline_ns`) is retired. Both
// spellings befriend the direct `N::peek` (clang 19 checked: the direct
// template reads `S::secret`, `N::I::peek` does not, on both sides).
namespace N {
template<class T> int peek(const T &);
inline namespace I {
  template<class T> int peek(const T &);
}
class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
