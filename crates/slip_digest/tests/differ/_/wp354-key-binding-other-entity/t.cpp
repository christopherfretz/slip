#include "side.h"
// `spec/landed/digest/WP-354.md` "The form." (WP-354): the substitution key of
// `usable<decltype(x)>` names the binding `x` by its owner's key and Kiln's
// local index. One spelling, two entities: `x` is the second binding of the
// decomposition on side A and the first on side B, so the keys differ.
template <class T> struct R { using type = T; };
template <class T> using RR = typename R<T>::type;
template <class K> struct M {
  template <class U, class V = RR<U>> static constexpr bool usable = true;
  template <class T> int f(T t) {
#ifdef B
    auto [x, y] = t;
#else
    auto [y, x] = t;
#endif
    if constexpr (usable<decltype(x)>) return 1;
    return 0;
  }
};
