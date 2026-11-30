// std: c++20
#include "side.h"
// WP-211 (Q4 variant): non-template member friend fn requalified in class template.
namespace N {
struct O { int g(int); };
template<class V> struct S {
#ifdef B
  friend int ::N::O::g(int);
#else
  friend int O::g(int);
#endif
};
S<int> s;
}
