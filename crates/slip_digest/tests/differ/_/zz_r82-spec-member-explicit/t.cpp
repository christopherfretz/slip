#include "side.h"
// Probe, an explicit specialization S<int> declares its own v; S<long> uses the primary.
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class X> struct S { template <class T> static constexpr bool v = false; };
template <> struct S<int> { template <class T> static constexpr bool v = true; };
template <class T, class E = void> struct VIP {};
#ifdef B
template <class T> struct VIP<T, enable_if_t<S<long>::v<T> >> { using U = T; };
#else
template <class T> struct VIP<T, enable_if_t<S<int>::v<T> >> { using U = T; };
#endif
}
