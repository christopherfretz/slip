#include "side.h"
// WP-106 FR2 (SF1 / W2): caller_g keys g via expr_profile::walk -> write_args(!unit_level), killing W2 non-unit_level mutant while caller_f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class X> constexpr bool h(X) { return true; }
template <class T> void f(T t) requires (h<T>(t));
template <class T> void g(T t) requires (h<U<T>>(t));
template <class T> void caller_f(T t) { f(t); }
template <class T> void caller_g(T t) { g(t); }
