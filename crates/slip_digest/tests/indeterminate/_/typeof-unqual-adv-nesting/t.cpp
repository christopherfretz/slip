#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 5: deep nesting):
// Deeply nested typeof_unqual inside StmtExpr -> LambdaExpr -> _Generic
// (default and assoc arms) -> requires-expression -> noexcept -> sizeof -> decltype,
// plus nested _Atomic and address_space inside typedef/alias/array/template-arg.
template <class T> using U = __typeof_unqual__(T);
template <class X> struct Wrap {};
typedef _Atomic int AtomicInt;
typedef AtomicInt AtomicInt2;
template <class X> using AliasA = _Atomic(X);
typedef __attribute__((address_space(1))) int AsInt;

// 1. Deeply nested typeof_unqual inside StmtExpr inside LambdaExpr inside
//    _Generic default arm inside noexcept inside sizeof inside decltype.
template <class T> int deep_default_arm(T) {
    using R = decltype(sizeof(noexcept(_Generic(0, int: 1, default: ([] {
        return ({
            if (int k = 0; k == 0) {
                (void)(U<T> *)0;
            }
            0;
        });
    }())))));
    return (int)sizeof(R);
}

// 2. Non-dependent deep nesting inside requires-expression -> _Generic ->
//    LambdaExpr (with init-capture) -> StmtExpr.
int deep_requires_nondep() {
    constexpr bool b = requires {
        sizeof(_Generic(0, int: ([p = static_cast<__typeof_unqual__(_Atomic int) *>(0)] {
            return ({ int y = 0; (void)p; y; });
        }()), default: 0));
    };
    return b ? 1 : 0;
}

// 3. Nested _Atomic / address_space through typedef, alias, array, atomic-ptr, template arg:
__typeof_unqual__(AtomicInt2) *nest_td_atomic;
template <class T> struct NestAlias { __typeof_unqual__(AliasA<T>) *m; };
__typeof_unqual__(_Atomic(int)[4]) *nest_atomic_arr;
__typeof_unqual__(_Atomic(int *)) *nest_atomic_ptr;
__typeof_unqual__(AsInt[4]) *nest_as_arr;
Wrap<const __typeof_unqual__(_Atomic int)> nest_wrap_atomic;
Wrap<const __typeof_unqual__(AsInt)> nest_wrap_as;

// 4. Clean nested control (no typeof_unqual of qualifier-bearing/dependent type
//    and no lambda-in-type):
int deep_clean() {
    constexpr bool b = requires {
        sizeof(_Generic(0, int: ([p = static_cast<const int *>(0)] {
            return ({ int y = 0; (void)p; y; });
        }()), default: 0));
    };
    return b ? 1 : 0;
}
