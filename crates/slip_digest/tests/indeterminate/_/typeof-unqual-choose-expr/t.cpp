#include "side.h"
// WP-106 FR2 (WA2 / n03): ChooseExpr arms scanned via children_into (h has non-dependent decltype int so only push_expr_scan catches the untaken arm); f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> auto f(T t) -> decltype(__builtin_choose_expr(1, (T *)0, 0));
template <class T> auto g(T t) -> decltype(__builtin_choose_expr(1, (U<T> *)0, 0));
auto h() -> decltype(__builtin_choose_expr(0, (__typeof_unqual__(_Atomic int) *)0, 0));
