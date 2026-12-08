#include "side.h"
// Probe, the qualifier is a non-dependent class template specialization.
// S<int>::v and S<long>::v are members of different classes; the partial
// specialization naming one is not the one naming the other.
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class X> struct S { template <class T> static constexpr bool v = sizeof(X) == sizeof(T); };
template <class T, class E = void> struct VIP {};
#ifdef B
template <class T> struct VIP<T, enable_if_t<S<long>::v<T> >> { using U = T; };
#else
template <class T> struct VIP<T, enable_if_t<S<int>::v<T> >> { using U = T; };
#endif
}
