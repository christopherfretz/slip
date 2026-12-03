#include "../head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = typename T::Nope> using GA = G3<T>;
GA g{n::S{}};
