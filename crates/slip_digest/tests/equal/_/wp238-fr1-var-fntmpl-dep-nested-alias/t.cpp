// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent FunctionTemplate friend, nested ns `::outer::inner::h2` vs `alias::h2`.
// clang++-19: identical canonical namespace `outer::inner` -> equal.
namespace outer { namespace inner { template <class U> int h2(U, long); template <class U> int h2(U, double); } }
namespace alias = outer::inner;
namespace legacy {
template <class T> struct S {
#ifdef B
  template <class U> friend int alias::h2(U, T);
#else
  template <class U> friend int ::outer::inner::h2(U, T);
#endif
};
}
