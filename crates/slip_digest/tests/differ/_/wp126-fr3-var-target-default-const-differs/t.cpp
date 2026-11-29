#include "side.h"
// WP-126 FR3 variant negative: the class template's default argument names
// another constant of the same value; the target changes, so it differs.
namespace N {
constexpr int K = 3;
constexpr int L = 3;
#ifdef B
template<int n = L> class X;
#else
template<int n = K> class X;
#endif
struct S {
  template<int n> friend class X;
};
}
