#include "side.h"
// Review probe (WP-352, Kiln WP-4824): the libstdc++ `_If_seed_seq` shape without the library: a member alias template of an engine with non-type parameters passes the injected class to an alias whose expansion is `enable_if_t<and_<...>::value>`. Side B spaces the user code differently; the sides compare equal and determinate.
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class... Ps> struct and_ { static constexpr bool value = (Ps::value && ...); };
template <class P> struct not_ { static constexpr bool value = !P::value; };
template <class X, class Y> struct is_same { static constexpr bool value = false; };
template <class X> struct is_same<X, X> { static constexpr bool value = true; };
template <class... C> using Require = enable_if_t<and_<C...>::value>;
template <class S, class E> using if_seq_for = Require<not_<is_same<S, E>>>;
template <class R, R a, R c> struct eng {
  template <class S> using if_s = if_seq_for<S, eng>;
  eng() {}
  explicit eng(R) {}
  template <class S, class = if_s<S>> explicit eng(S &) {}
  R operator()() { return a + c; }
};
using minstd = eng<unsigned long, 16807UL, 0UL>;
struct seq {};
#ifdef B
unsigned long use ( seq & s ) { minstd e ( s ) ; minstd f ( 1UL ) ; return e ( ) + f ( ) ; }
#else
unsigned long use(seq &s) { minstd e(s); minstd f(1UL); return e() + f(); }
#endif
