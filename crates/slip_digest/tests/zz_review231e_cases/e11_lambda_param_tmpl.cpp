// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = VT(typename T::X)> using GA3 = G3<T>;
template <class U> int f() { auto l = [](decltype(GA3{U{}}) *p = nullptr) { return 0; }; return l(); }
int u = f<n::S>();
