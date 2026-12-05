// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent Function friend, nested ns `::outer::inner::h(T)` vs `outer::inner::h(T)`.
// clang++-19: identical canonical namespace `outer::inner` -> equal.
namespace outer { namespace inner { int h(long); int h(double); } }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::outer::inner::h(T);
#else
  friend int outer::inner::h(T);
#endif
};
}
