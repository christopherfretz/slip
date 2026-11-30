#include "side.h"
// WP-106 FR2 (WA2 / n04): StmtExpr body scanned via stmt_expr_body and push_stmt_scan (h has non-dependent decltype int so only push_expr_scan catches it).
template <class T> using U = __typeof_unqual__(T);
template <class T> int g(T t) { using X = decltype(({ (U<T> *)0; })); return __is_same(X, int *); }
int h() { using X = decltype(({ (__typeof_unqual__(_Atomic int) *)0; 0; })); return (int)sizeof(X); }
