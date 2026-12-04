// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
namespace q { template <class T, class = VT(typename T::X)> using GA3 = G3<T>; }
void f() { using q::GA3; GA3 g{n::S{}}; (void)g; }
