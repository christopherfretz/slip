// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for
// `indeterminate/_/wp126-fr3-var-requires-const-differs`: another constant of
// the same value in the requires-clause, primary and friend changed together.
namespace N {
constexpr int K = 3;
constexpr int L = 3;
#ifdef B
template<int n> requires (n > L) class X;
struct S {
  template<int n> requires (n > L) friend class N::X;
};
#else
template<int n> requires (n > K) class X;
struct S {
  template<int n> requires (n > K) friend class N::X;
};
#endif
}
