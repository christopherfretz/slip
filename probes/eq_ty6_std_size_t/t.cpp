// std: c++20
#include "side.h"
namespace std { using size_t = decltype(sizeof(0)); }
namespace N {
constexpr int K = 2;
using Sz = unsigned long;
template<class U, std::size_t n> struct X;
struct S {
#ifdef B
  template<class U, std::size_t n> friend struct N::X;
#else
  template<class U, std::size_t n> friend struct X;
#endif
};
}
