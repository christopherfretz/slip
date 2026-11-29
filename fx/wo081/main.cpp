
namespace lib {
struct A { int v; };
A operator+(A x, A y) { return {x.v + y.v}; }
}
#define DT_ADD(x, y) decltype((x) + (y))

template <class T>
auto dt_ret_direct(T a) -> decltype(a + a) {
    using R = decltype(a + a);
    return R{a.v};
}
template <class T>
auto dt_ret_macro(T a) -> DT_ADD(a, a) {
    using R = DT_ADD(a, a);
    return R{a.v};
}
template <class T>
using DtAliasDirect = decltype(T{} + T{});
template <class T>
using DtAliasMacro = DT_ADD(T{}, T{});

lib::A r1 = dt_ret_direct(lib::A{1});
lib::A r2 = dt_ret_macro(lib::A{2});
DtAliasDirect<lib::A> r3{3};
DtAliasMacro<lib::A> r4{4};
