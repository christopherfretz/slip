// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): GNU/C extension positions formerly covered by deleted
// refusal tests (`_Generic` type-control & default-first order,
// `__builtin_choose_expr`, GNU statement expression, qualified CTAD).
template <class T> using U = __typeof_unqual__(T);
using UQ = __typeof_unqual__(_Atomic int);
template <class X> struct Outer { template <class V> struct A { A(V); }; };
#ifdef B
template <class T> auto gen_def_first(T t) -> decltype(_Generic(t, default: 2.0, T: 1));
template <class T> auto gen_type_ctrl(T) -> decltype(_Generic(T, default: 2.0, int: 1));
template <class T> auto choose_fn(T t) -> decltype(__builtin_choose_expr(1, (T *)0, 0));
int stmtexpr_fn() { using X = decltype(({ (_Atomic int *)0; })); return __is_same(X, int *); }
template <class T> void ctad_req(T t) requires (sizeof(Outer<_Atomic int>::A(t)) > 0);
#else
template <class T> auto gen_def_first(T t) -> decltype(_Generic(t, default: 2.0, U<T>: 1));
template <class T> auto gen_type_ctrl(T) -> decltype(_Generic(U<T>, default: 2.0, int: 1));
template <class T> auto choose_fn(T t) -> decltype(__builtin_choose_expr(1, (U<T> *)0, 0));
int stmtexpr_fn() { using X = decltype(({ (UQ *)0; })); return __is_same(X, int *); }
template <class T> void ctad_req(T t) requires (sizeof(Outer<UQ>::A(t)) > 0);
#endif
