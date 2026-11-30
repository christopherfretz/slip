#include "side.h"
// WP-106 FR2 (SF2 / X07): UnaryExprOrTypeTraitExpr trait_type_arg scan in push_expr_scan while f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> struct Sz { char a[1 + __is_const(T)]; };
template <class T> void f(T, char (*)[sizeof(Sz<T>)]);
template <class T> void g(T, char (*)[sizeof(Sz<U<T>>)]);
