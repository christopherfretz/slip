// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = VT(typename T::X)> using GA3 = G3<T>;
struct M { static inline GA3 g{n::S{}}; };
