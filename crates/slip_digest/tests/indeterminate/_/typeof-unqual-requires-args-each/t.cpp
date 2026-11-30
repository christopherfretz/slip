#include "side.h"
// WP-106 FR2 (SF4 / X14): caller_g keys g via expr_profile::push_args ARGS_EACH branch, killing expr_profile.rs:331 mutant while caller_f stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T, int N> constexpr bool h(T) { return true; }
template <class T> void f(T t) requires (h<T, 1>(t));
template <class T> void g(T t) requires (h<U<T>, 1>(t));
template <class T> void caller_f(T t) { f(t); }
template <class T> void caller_g(T t) { g(t); }
