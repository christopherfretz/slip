#include "side.h"
// WP-267 (WP-153 §8 `subst-partial-match-lost`): two partials match, one
// wins partial ordering; `T::s` binds `Base::s` on side B. Both matches'
// units differ, the losing one's too.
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
template <class T, class U, class = void> struct pm { static const int v = 0; };
template <class T, class U> struct pm<T, U, decltype(void(T::s()))> { static const int v = 1; };
template <class T> struct pm<T, int, decltype(void(T::s()))> { static const int v = 2; };
int u = pm<n::S, int>::v;
