// std: c++26
#include "side.h"
// §10.8 a dependent operand: two aliases of one type.
template <class T> struct W {
    using P = T;
    using R = T;
#ifdef B
    static constexpr auto v = ^^R;
#else
    static constexpr auto v = ^^P;
#endif
};
