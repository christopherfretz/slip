// std: c++20
#include "head.h"
template <class T, class D> struct PG { PG(T) {} };
template <class T> struct PG<T, void> { PG(T) {} int m; };
template <class T, class D = void_t<typename T::X>> using PGA = PG<T, D>;
PGA g{n::S{}};
