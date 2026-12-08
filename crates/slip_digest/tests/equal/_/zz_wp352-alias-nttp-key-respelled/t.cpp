#include "side.h"
// Review probe (WP-352, Kiln WP-4824): an alias template passing a dependent non-type argument to another alias template, spaced differently on side B, compares equal and determinate.
template <bool C, class T, class F> struct cond { using type = T; };
template <class T, class F> struct cond<false, T, F> { using type = F; };
template <bool C, class T, class F> using cond_t = typename cond<C, T, F>::type;
constexpr bool p(int) { return true; }
#ifdef B
template <class T> using A = cond_t< p ( T ( ) ) , int , long >;
#else
template <class T> using A = cond_t<p(T()), int, long>;
#endif
template <class T> struct U { A<T> a; };
