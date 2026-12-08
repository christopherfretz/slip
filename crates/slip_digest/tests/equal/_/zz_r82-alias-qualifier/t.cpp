#include "side.h"
// Probe, the qualifier spelled through an alias of the same class.
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class X> struct S { template <class T> static constexpr bool v = __is_pointer(T); };
using SI = S<int>;
template <class T, class E = void> struct VIP {};
#ifdef B
template <class T> struct VIP<T, enable_if_t<SI::v<T> >> { using U = T; };
#else
template <class T> struct VIP<T, enable_if_t<S<int>::v<T> >> { using U = T; };
#endif
}
