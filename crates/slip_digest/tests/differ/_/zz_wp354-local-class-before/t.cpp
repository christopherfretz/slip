#include "side.h"
// Review probe (WP-354): a local class with a member function that declares
// a variable, added before the decomposition, numbers its own locals: the
// decomposition's Kiln index, and the key naming its binding, stay equal.
template <class T> struct R { using type = T; };
template <class T> using RR = typename R<T>::type;
template <class K> struct M {
  template <class U, class V = RR<U>> static constexpr bool usable = true;
  template <class T> int f(T t) {
#ifdef B
    struct Q { int g() { int z = 0; return z; } };
#endif
    auto [x, y] = t;
    if constexpr (usable<decltype(x)>) return 1;
    return 0;
  }
};
