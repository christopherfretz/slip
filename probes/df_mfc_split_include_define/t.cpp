// std: c++20
#include "side.h"

#ifdef B
#define HEAD template<decltype(L+0) k> requires (k > 0)
#else
#define HEAD template<decltype(K+0) k> requires (k > 0)
#endif
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int k> requires (k > 0) struct X;
struct S {
  HEAD
#include "nm.h"
};
}
