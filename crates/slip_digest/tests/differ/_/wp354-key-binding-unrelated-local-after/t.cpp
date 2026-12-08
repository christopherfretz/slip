#include "side.h"
// `spec/landed/digest/WP-354.md` "The form." (WP-354): an unrelated variable added
// after the decomposition, or inside a lambda before it (a call operator
// numbers its own locals), leaves the decomposition's Kiln local index as it
// was: the owner changes and the key that names the binding does not.
template <class T> struct R { using type = T; };
template <class T> using RR = typename R<T>::type;
template <class K> struct M {
  template <class U, class V = RR<U>> static constexpr bool usable = true;
  template <class T> int f(T t) {
#ifdef B
    [] { int z = 0; return z; }();
#endif
    auto [x, y] = t;
    if constexpr (usable<decltype(x)>) return 1;
#ifdef B
    int w = 0;
    return w;
#endif
    return 0;
  }
};
