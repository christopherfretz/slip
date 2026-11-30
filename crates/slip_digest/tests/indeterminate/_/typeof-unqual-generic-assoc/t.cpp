#include "side.h"
// WP-106 FR2 (WA2 / n01): GenericSelectionExpr association types scanned via generic_assocs (h has non-dependent decltype double so only push_expr_scan catches it); f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> auto f(T t) -> decltype(_Generic(t, T: 1, default: 2.0));
template <class T> auto g(T t) -> decltype(_Generic(t, U<T>: 1, default: 2.0));
auto h(int t) -> decltype(_Generic(t, __typeof_unqual__(_Atomic int): 1, default: 2.0));
