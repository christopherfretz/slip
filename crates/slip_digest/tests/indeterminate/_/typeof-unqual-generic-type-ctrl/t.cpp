#include "side.h"
// WP-106 FR2 (WA2 / n02): GenericSelectionExpr type-operand control scanned via generic_control (h has non-dependent decltype double so only push_expr_scan catches it); f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> auto f(T t) -> decltype(_Generic(T, int: 1, default: 2.0));
template <class T> auto g(T t) -> decltype(_Generic(U<T>, int: 1, default: 2.0));
auto h() -> decltype(_Generic(__typeof_unqual__(_Atomic int), int: 1, default: 2.0));
