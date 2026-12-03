// std: c++20
#include "side.h"
// review-238 Z1: DEPENDENT Function friend, qualifier names a different
// namespace (pure namespace): `::acme::h` vs `::other::h`.
namespace acme { int h(int); }
namespace other { int h(int); }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::other::h(T);
#else
  friend int ::acme::h(T);
#endif
private:
  int p = 1;
};
}
template struct legacy::S<int>;
