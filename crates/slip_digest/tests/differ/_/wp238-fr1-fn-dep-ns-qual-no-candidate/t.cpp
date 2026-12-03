// std: c++20
#include "side.h"
// review-238 Z8: DEPENDENT Function friend whose qualifier names a different
// namespace, and no single candidate at the definition (`entity` none, `found`
// empty): `::acme::h(T)` vs `::other::h(T)`. clang 19 befriends `acme::h(long)`
// vs `other::h(long)` in `S<long>`.
namespace acme { int h(long); int h(double); }
namespace other { int h(long); int h(double); }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::other::h(T);
#else
  friend int ::acme::h(T);
#endif
private:
  static const int p = 1;
};
}
