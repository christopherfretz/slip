// std: c++20
#include "head.h"
template <class T, class D> struct G2 { G2(T) {} };
template <class T, class D = typename T::X> using GD = G2<T, D>;
GD g{n::S{}};
#ifdef PROOF
static_assert(!__is_same(decltype(g), G2<n::S, Base::X>), "binds Base::X");
#endif
