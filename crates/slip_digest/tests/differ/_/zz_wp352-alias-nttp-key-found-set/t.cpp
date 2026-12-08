#include "side.h"
// Review probe (WP-352, Kiln WP-4824): an alias template passes a dependent non-type argument to another alias template (the libstdc++ `borrowed_subrange_t` / `_If_seed_seq` shape). Side B adds an overload to the found set of `p` in that argument; the alias must differ.
template <bool C, class T, class F> struct cond { using type = T; };
template <class T, class F> struct cond<false, T, F> { using type = F; };
template <bool C, class T, class F> using cond_t = typename cond<C, T, F>::type;
constexpr bool p(int) { return true; }
#ifdef B
constexpr bool p(long) { return false; }
#endif
template <class T> using A = cond_t<p(T()), int, long>;
