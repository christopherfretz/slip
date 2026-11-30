#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 4: unnamed, inline, and local scopes):
// Templates/types/functions inside anonymous namespace, inline namespace, and
// local struct inside a function template body carrying typeof_unqual, _Atomic,
// address_space, _Generic, StmtExpr, and DependentBitInt.
namespace {
template <class T> struct AnonBitInt { _BitInt(8 + __is_same(__typeof_unqual__(T), int)) m; };
auto anon_generic(int x) -> decltype(_Generic(x, __typeof_unqual__(_Atomic int): 1, default: 2.0));
int anon_stmt() { using X = decltype(({ static_cast<__typeof_unqual__(_Atomic int) *>(0); 0; })); return (int)sizeof(X); }
template <class T> struct AnonClean { T *p; };
}

inline namespace v1 {
template <class T> using InlU = __typeof_unqual__(T);
template <class T> struct InlAtomic { __typeof_unqual__(_Atomic(T)) *p; };
__typeof_unqual__(__attribute__((address_space(1))) int) *inl_as;
template <class T> auto inl_gen(T t) -> decltype(_Generic(InlU<T>, int: 1, default: 2.0));
template <class T> struct InlClean { __typeof_unqual__(T *) p; };
}

template <class T> int local_host(T t) {
    struct Local {
        __typeof_unqual__(T) f1;
        __typeof_unqual__(_Atomic int) *f2;
        int m(int x) {
            using G = decltype(_Generic(x, __typeof_unqual__(_Atomic int): 1, default: 2.0));
            using S = decltype(({ static_cast<__typeof_unqual__(T) *>(0); 0; }));
            return (int)(sizeof(G) + sizeof(S));
        }
    };
    Local loc{};
    (void)t;
    return loc.m(0);
}

template <class T> int local_clean_host(T t) {
    struct LocalClean {
        __typeof_unqual__(T *) p;
        int m(int x) { return x; }
    };
    LocalClean loc{};
    (void)t;
    return loc.m(0);
}
