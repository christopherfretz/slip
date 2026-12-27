// std: c++26
#include "side.h"
// §10.8 a dependent operand: a type and an alias of it.
template <class T> struct W {
    using P = T;
    using R = T;
#ifdef B
    static constexpr auto v = ^^P;
#else
    static constexpr auto v = ^^T;
#endif
};
