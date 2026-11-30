// std: c++20
#include "side.h"
// WP-211 (Q4 variant): non-template friend fn in class template through a macro.
#define FR(q) friend int q g(int);
namespace N {
int g(int);
template<class V> struct S {
#ifdef B
  FR(N::)
#else
  FR()
#endif
};
}
