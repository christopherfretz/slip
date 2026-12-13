#include "side.h"
// Review probe (WP-5197, WP-435 shape): a dependent alias whose later
// parameters default to a decltype of the earlier ones; taking the defaults
// or naming them through another alias spelling of the same type is equal.
template<class F, class V> using res_t = decltype(F{}(V{}));
template<class F, class V, class R, int K> struct Z {};
template<class F, class V, class R = res_t<F, V>, int K = sizeof(R)>
using get_t = Z<F, V, R, K>;
template<class F, class V> using res2_t = res_t<F, V>;
#ifdef B
template<class first, class Vs> void h(get_t<first, Vs, res2_t<first, Vs>>);
#else
template<class first, class Vs> void h(get_t<first, Vs>);
#endif
