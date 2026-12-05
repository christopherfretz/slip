#include "side.h"
// WP-267 (WP-153 §8 `subst-partial-variable`): a variable template's
// partial specialisation; `T::s` binds `Base::s` on side B.
struct Base { static int s(); };
namespace n {
struct S : Base {
#ifdef B
  static int h();
#else
  static int s();
#endif
};
}
template <class T, class = void> constexpr int hv = 0;
template <class T> constexpr int hv<T, decltype(void(T::s()))> = 1;
int u = hv<n::S>;
