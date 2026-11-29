// std: c++20
#include "side.h"

#define HEAD template<decltype(K+0) k> requires (k > 0)
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int k> requires (k > 0) struct X;
struct S {
  HEAD
#include "nm.h"
};
}
