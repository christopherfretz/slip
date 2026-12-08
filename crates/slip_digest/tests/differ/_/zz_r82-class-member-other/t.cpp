#include "side.h"
// Probe, two non-template classes each with a member variable template v.
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
struct A { template <class T> static constexpr bool v = __is_pointer(T); };
struct C { template <class T> static constexpr bool v = __is_pointer(T); };
template <class T, class E = void> struct VIP {};
#ifdef B
template <class T> struct VIP<T, enable_if_t<C::v<T> >> { using U = T; };
#else
template <class T> struct VIP<T, enable_if_t<A::v<T> >> { using U = T; };
#endif
}
