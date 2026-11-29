// std: c++20
#include "side.h"
namespace N {
template<class U> struct X;
template<class U> struct X<U*> {};
struct S {
#ifdef B
  template<class U> friend struct N::X<U*>;
#else
  template<class U> friend struct N::X;
#endif
};
}
