// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent Function friend, `::outer::inner::h(T)` vs `::outer::other::h(T)` (no single candidate).
// clang++-19: `S<long>` befriends `outer::inner::h(long)` vs `outer::other::h(long)` -> must differ.
namespace outer {
namespace inner { int h(long); int h(double); }
namespace other { int h(long); int h(double); }
}
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::outer::other::h(T);
#else
  friend int ::outer::inner::h(T);
#endif
};
}
