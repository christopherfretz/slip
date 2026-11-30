#include "side.h"
// WP-106 FR1 (W1): functional cast U<T>(t) in requires-clause hits expr_profile directly while T(t) stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> void f(T t) requires requires { T(t); } {}
template <class T> void g(T t) requires requires { U<T>(t); } {}
