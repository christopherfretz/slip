// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U> int f(U, int x) { switch (x) { case sizeof(GA3{U{}}): return 1; } return 0; }
int u = f(n::S{}, 1);
