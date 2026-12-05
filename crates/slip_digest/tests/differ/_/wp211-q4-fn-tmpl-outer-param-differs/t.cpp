// std: c++20
#include "side.h"
// WP-211 (Q4 meaning change): friend depends on outer class template parameter V;
// unqualified declares a new friend for non-int V while qualified N::peek only matches int.
namespace N {
template<class T> int peek(int, T);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(V, T);
#else
  template<class T> friend int peek(V, T);
#endif
};
}
