#include "side.h"
// WP-106 FR2 (SF2 / X08): RequiresExpr scan in push_expr_scan while f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> void f(T, char (*)[1 + requires { requires __is_const(T); }]);
template <class T> void g(T, char (*)[1 + requires { requires __is_const(U<T>); }]);
