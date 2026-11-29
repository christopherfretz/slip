// std: c++20
#include "side.h"
using GSz = unsigned long;
namespace N {
constexpr int K = 2;
using Sz = unsigned long;
template<class U, GSz n> struct X;
struct S {
#ifdef B
  template<class U, GSz n> friend struct N::X;
#else
  template<class U, GSz n> friend struct X;
#endif
};
}
