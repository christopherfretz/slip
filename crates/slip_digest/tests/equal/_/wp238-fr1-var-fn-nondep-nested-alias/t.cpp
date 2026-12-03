// std: c++20
#include "side.h"
// WP-238 FR1 variant: non-dependent Function friend, nested ns vs namespace alias.
// clang++-19: both resolve to `outer::inner::h(legacy::C)` -> equal.
namespace legacy { struct C; }
namespace outer { namespace inner { int h(legacy::C); } }
namespace alias = outer::inner;
namespace legacy {
struct C {
#ifdef B
  friend int alias::h(C);
#else
  friend int ::outer::inner::h(C);
#endif
};
}
