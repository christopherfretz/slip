// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent FunctionTemplate friend, `::outer::inner::h2` vs `::outer::other::h2`.
// clang++-19: `S<long>` befriends `inner::h2` vs `other::h2` -> must differ.
namespace outer {
namespace inner { template <class U> int h2(U, long); template <class U> int h2(U, double); }
namespace other { template <class U> int h2(U, long); template <class U> int h2(U, double); }
}
namespace legacy {
template <class T> struct S {
#ifdef B
  template <class U> friend int ::outer::other::h2(U, T);
#else
  template <class U> friend int ::outer::inner::h2(U, T);
#endif
};
}
