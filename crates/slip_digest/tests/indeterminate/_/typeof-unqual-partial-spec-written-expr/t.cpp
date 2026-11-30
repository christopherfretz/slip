#include "side.h"
// WP-106 FR2 (SF4 / X13): v<_Atomic int> is clean, pi.args holds canonical Value(0), and own_spelling::profiled_expr skips non-dependent r.template_args; only templ.rs:420 scanning args_as_written catches it.
template <class X> constexpr int v = 0;
constexpr int k = v<_Atomic int>;
template <class T, int N> struct F {};
template <class T> struct F<T, v<__typeof_unqual__(_Atomic int)>> { static constexpr int m = 1; };
