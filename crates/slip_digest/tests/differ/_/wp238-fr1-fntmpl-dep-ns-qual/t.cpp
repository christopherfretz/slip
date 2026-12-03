// std: c++20
#include "side.h"
// review-238 Z2: DEPENDENT Function template friend, qualifier names a
// different namespace: `::acme::h2` vs `::other::h2`.
namespace acme { template <class U, class V> int h2(U, V); }
namespace other { template <class U, class V> int h2(U, V); }
namespace legacy {
template <class T> struct S {
#ifdef B
  template <class U> friend int ::other::h2(U, T);
#else
  template <class U> friend int ::acme::h2(U, T);
#endif
private:
  int p = 1;
};
}
