// std: c++20
#include "side.h"
// Kiln WP-3736 (`5cc1184e4`): dependent `__typeof_unqual__(T)` is canonical and
// distinct from `T` across cast profiles, `_Generic`, `requires`, NNS, template
// arguments, and default template arguments (determinate on both sides, valid
// C++20 in clang++-19).
template <class T> using U = __typeof_unqual__(T);
template <class T> struct Box { static constexpr int v = 1; };
template <class T> concept C = sizeof(T) > 0;
#ifdef B
template <class T> auto cast_fn(T t) -> decltype(static_cast<T>(t));
template <class T> auto gen_fn(T t) -> decltype(_Generic(t, T: 1, default: 2.0));
template <class T> requires C<T> void req_fn(T);
template <class T> int nns_fn() { return Box<T>::v; }
template <class T, class V = T> struct DefBox {};
#else
template <class T> auto cast_fn(T t) -> decltype(static_cast<U<T>>(t));
template <class T> auto gen_fn(T t) -> decltype(_Generic(t, U<T>: 1, default: 2.0));
template <class T> requires C<U<T>> void req_fn(T);
template <class T> int nns_fn() { return Box<U<T>>::v; }
template <class T, class V = U<T>> struct DefBox {};
#endif
