// std: c++20
#include "side.h"
// WP-126 FR1: requalifying a friend class template (including one whose
// primary declaration has a default template argument) must stay equal.
namespace N {
template<class U = int> class X;
struct S {
#ifdef B
  template<class U> friend class N::X;
#else
  template<class U> friend class X;
#endif
};
}
