#include "side.h"
// Review probe (WP-354): one spelling `decltype(x)` names the enclosing
// function's binding, which the lambda captures, on side A and the lambda's
// own binding on side B. Both have Kiln local index 0 and position 0 in
// their own function, so only the owner tells them apart: the keys differ.
template <class T> struct R { using type = T; };
template <class T> using RR = typename R<T>::type;
template <class K> struct M {
  template <class U, class V = RR<U>> static constexpr bool usable = true;
  template <class T> int f(T t) {
    auto [x, y] = t;
    return [&] {
#ifdef B
      auto [x, z] = t;
#endif
      if constexpr (usable<decltype(x)>) return 1;
      return 0;
    }();
  }
};
