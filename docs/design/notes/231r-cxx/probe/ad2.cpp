#include "../head.h"
template <class T> struct G3 { G3(T) {} };
template <class T> requires (sizeof(typename T::Nope) > 0) using GA = G3<T>;
GA g{n::S{}};
