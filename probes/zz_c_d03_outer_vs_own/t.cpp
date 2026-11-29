// std: c++20
#include "side.h"
namespace N {
template<class U, U v> struct X;
template<class T> struct S {
#ifdef B
  template<class U, T v> friend struct N::X;
#else
  template<class U, U v> friend struct N::X;
#endif
};
S<int> s;
}
