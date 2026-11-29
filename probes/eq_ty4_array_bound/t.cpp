// std: c++20
#include "side.h"
namespace N {
constexpr int K = 2;
using Sz = unsigned long;
template<class U, int (*p)[K]> struct X;
struct S {
#ifdef B
  template<class U, int (*p)[K]> friend struct N::X;
#else
  template<class U, int (*p)[K]> friend struct X;
#endif
};
}
