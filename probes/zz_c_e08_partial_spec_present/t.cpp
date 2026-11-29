// std: c++20
#include "side.h"
namespace N {
template<class U> struct X;
template<class U> struct X<U*> { int a; };
template<class V> struct S {
#ifdef B
  template<class U> friend struct N::X;
#else
  template<class U> friend struct X;
#endif
};
S<int> s;
}
