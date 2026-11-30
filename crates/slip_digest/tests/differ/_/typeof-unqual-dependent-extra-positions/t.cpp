// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): dependent `__typeof_unqual__` across the remaining AST
// positions formerly covered by deleted refusal tests: `_Atomic(T)`, TTP spec
// `TT<T>`, array element `T[4]`, base spec, `explicit(bool)`, `noexcept`,
// type-constraint, trailing requires, concept body, NTTP type & default,
// partial spec, C-style/functional casts, `sizeof`, `requires`-expr, `__typeof__`.
template <class T> using U = __typeof_unqual__(T);
template <class X> struct Bx {};
template <class V, class T> concept CT = __is_const(T);
template <class T> concept C = __is_const(T);
template <class T> struct Sz { char a[1 + __is_const(T)]; };
template <class A, class B2> struct PS {};
#ifdef B
template <class T> struct AtDep { T *m; };
template <template <class> class TT, class T> struct TtpDep { TT<T> *m; };
template <class T> struct ArrDep { T m[4]; };
template <class T> struct BaseDep : Bx<T> {};
struct ExplDep { template <class T> explicit(__is_const(T)) ExplDep(T); };
template <class T> void noexc_dep(T) noexcept(__is_const(T));
template <class T, CT<T> V> void tc_dep(T, V);
template <class T> void tr_dep(T) requires C<T>;
template <class T> int cbody_dep(T) { return C<T>; }
template <class T, T *P> void nttp_ty_dep(T);
template <class T, int N = __is_const(T)> int nttp_def_dep(T) { return N; }
template <class T> struct PS<T, T> {};
template <class T> auto ccast_dep(T t) -> decltype((T)t);
template <class T> auto fcast_dep(T t) -> decltype(T(t));
template <class T> void sz_dep(T, char (*)[sizeof(Sz<T>)]);
template <class T> void reqe_dep(T, char (*)[1 + requires { requires __is_const(T); }]);
template <class T> auto typeof_dep(T t) -> __typeof__(static_cast<T>(t));
#else
template <class T> struct AtDep { __typeof_unqual__(_Atomic(T)) *m; };
template <class T> struct ArrDep { __typeof_unqual__(T[4]) m; };
template <template <class> class TT, class T> struct TtpDep { __typeof_unqual__(TT<T>) *m; };
template <class T> struct BaseDep : Bx<U<T>> {};
struct ExplDep { template <class T> explicit(__is_const(U<T>)) ExplDep(T); };
template <class T> void noexc_dep(T) noexcept(__is_const(U<T>));
template <class T, CT<U<T>> V> void tc_dep(T, V);
template <class T> void tr_dep(T) requires C<U<T>>;
template <class T> int cbody_dep(T) { return C<U<T>>; }
template <class T, U<T> *P> void nttp_ty_dep(T);
template <class T, int N = __is_const(U<T>)> int nttp_def_dep(T) { return N; }
template <class T> struct PS<T, U<T>> {};
template <class T> auto ccast_dep(T t) -> decltype((U<T>)t);
template <class T> auto fcast_dep(T t) -> decltype(U<T>(t));
template <class T> void sz_dep(T, char (*)[sizeof(Sz<U<T>>)]);
template <class T> void reqe_dep(T, char (*)[1 + requires { requires __is_const(U<T>); }]);
template <class T> auto typeof_dep(T t) -> __typeof__(static_cast<U<T>>(t));
#endif
