// std: c++20
#include "side.h"
// WP-211 (Q4 variant): non-template friend fn in class template, instantiated.
namespace N {
int g(int);
template<class V> struct S {
#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
};
S<int> s;
}
