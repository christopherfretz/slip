#include "../head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = VT(typename T::X)> using GA3 = G3<T>;
G3 g{n::S{}};
GA3<n::S> h{n::S{}};
