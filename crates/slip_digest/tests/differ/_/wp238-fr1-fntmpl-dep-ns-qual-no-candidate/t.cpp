// std: c++20
#include "side.h"
// review-238 Z9: DEPENDENT Function template friend whose qualifier names a
// different namespace, no candidate corresponding at the definition (`entity`
// none, `found` empty): `::acme::h2` vs `::other::h2`.
namespace acme { template <class U> int h2(U, long); template <class U> int h2(U, double); }
namespace other { template <class U> int h2(U, long); template <class U> int h2(U, double); }
namespace legacy {
template <class T> struct S {
#ifdef B
  template <class U> friend int ::other::h2(U, T);
#else
  template <class U> friend int ::acme::h2(U, T);
#endif
private:
  static const int p = 1;
};
}
