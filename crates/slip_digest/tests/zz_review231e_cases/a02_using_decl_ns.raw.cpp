// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
namespace q { template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }
namespace m { using q::GA3; }
m::GA3 g{n::S{}};
