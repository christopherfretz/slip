// std: c++20
#include "side.h"
// WP-211 (Q4 variant): old-root migration (N::g -> ::N::g) for non-template friend fn in class template.
namespace N {
int g(int);
template<class V> struct S {
#ifdef B
  friend int ::N::g(int);
#else
  friend int N::g(int);
#endif
};
}
