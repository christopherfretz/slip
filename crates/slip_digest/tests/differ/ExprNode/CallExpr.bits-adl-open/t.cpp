#include "side.h"

namespace assoc {
struct Arg { constexpr operator int() const { return 4; } };
constexpr bool check(Arg) { return true; }
}

constexpr bool check(int) { return false; }
struct Base { static constexpr assoc::Arg arg{}; };

template<class T> struct Claim : Base, T {
#ifdef B
    static_assert(::check(Claim::arg));
#else
    static_assert(check(Claim::arg));
#endif
};

template<class T> struct Typed {
#ifdef B
    static_assert(::check(T{}));
#else
    static_assert(check(T{}));
#endif
};
