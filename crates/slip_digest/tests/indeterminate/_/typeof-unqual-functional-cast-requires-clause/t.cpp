#include "side.h"
// WP-106 FR2 (SF1 / W1): caller_g keys g via expr_profile::walk only, killing CXXUnresolvedConstructExpr canonical(t) mutant while caller_f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> void f(T t) requires (sizeof(T(t)) > 0);
template <class T> void g(T t) requires (sizeof(U<T>(t)) > 0);
template <class T> void caller_f(T t) { f(t); }
template <class T> void caller_g(T t) { g(t); }
