// std: c++20
#include "side.h"
namespace N {
template<class U, int v> struct X;
template<class T> struct S {
#ifdef B
  template<class U, decltype(sizeof(T)) v> friend struct N::X;
#else
  template<class U, decltype(sizeof(T)) v> friend struct X;
#endif
};
}
