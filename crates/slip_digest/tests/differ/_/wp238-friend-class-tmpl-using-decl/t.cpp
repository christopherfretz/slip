// std: c++20
#include "side.h"
// WP-238 (FD-1): moving/changing a using-declaration inside N changes a friend class template binding.
namespace N {
namespace sub1 { template <class T> struct X {}; }
namespace sub2 { template <class T> struct X {}; }
#ifdef B
using sub2::X;
#else
using sub1::X;
#endif
struct C {
  template <class T> friend class X;
};
}
