#include "side.h"
// WP-106 FR2 adversarial sweep (FR2-M20 / X13 pin):
// Partial specialisation with non-dependent NTTP expression whose lost sugar
// lives only in InitListExpr::syntactic_list (evaluated to Value(1) in pi.args
// and dropped from the semantic InitListExpr walked by own_spelling::profiled_expr);
// killed exclusively by templ.rs:420 scanning args_as_written.
template <class X> constexpr int idx = 0;
constexpr int k_idx = idx<const _Atomic int>;
struct Arr { int a[2]; };
template <class T, int N> struct F {};
template <class T> struct F<T, Arr{ { [idx<const __typeof_unqual__(_Atomic int)>] = 1 } }.a[0]> {
    static constexpr int m = 1;
};
