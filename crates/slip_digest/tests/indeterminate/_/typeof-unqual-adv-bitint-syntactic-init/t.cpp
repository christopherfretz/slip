#include "side.h"
// WP-106 FR2 adversarial sweep (FR2-M01 pin):
// Array designator index in InitListExpr lives only in Kiln's syntactic_list
// (dropped from the semantic InitListExpr walked by expr_profile::walk), so
// caller_g keying g's DependentBitInt width profile is caught exclusively by
// Walk::profile_lost_sugar in expr_dep::profile.
template <class X> constexpr int idx = 0;
constexpr int k_idx = idx<const _Atomic int>;
struct Arr { int a[2]; };
template <class T> void g(_BitInt(8 + Arr{ { [idx<const __typeof_unqual__(_Atomic int)>] = 1 } }.a[0] + sizeof(T)));
template <class T> void caller_g() { g<T>(0); }
