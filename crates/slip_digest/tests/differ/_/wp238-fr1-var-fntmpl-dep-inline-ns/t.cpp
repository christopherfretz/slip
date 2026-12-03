// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent FunctionTemplate friend, `::acme::h2(U, T)` vs `::acme::v1::h2(U, T)`
// with late `acme::h2(U, long)`.
// clang++-19: `S<long>` befriends `acme::h2(U, long)` on side A, does not on side B -> must differ.
namespace acme { inline namespace v1 { template <class U> int h2(U, double); } }
namespace legacy {
template <class T> struct S {
#ifdef B
  template <class U> friend int ::acme::v1::h2(U, T);
#else
  template <class U> friend int ::acme::h2(U, T);
#endif
};
}
namespace acme { template <class U> int h2(U, long); }
