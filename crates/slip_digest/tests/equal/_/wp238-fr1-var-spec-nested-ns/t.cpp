// std: c++20
#include "side.h"
// WP-238 FR1 variant: Specialization friend (dep & non-dep) in nested ns:
// `g<>` vs `::outer::inner::g<>` vs `outer::inner::g<>`.
// clang++-19: identical `found` and target -> equal.
namespace outer {
namespace inner {
template <class U> int g(U);
template <class T> struct S {
#ifdef B
  friend int ::outer::inner::g<>(S);
#else
  friend int g<>(S);
#endif
};
struct C {
#ifdef B
  friend int outer::inner::g<>(C);
#else
  friend int g<>(C);
#endif
};
}
}
