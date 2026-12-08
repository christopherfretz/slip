#include "side.h"
// WP-344 (digest §3.2, §3.4): two partial specialisations whose arguments
// name different variable templates are different entities: requalifying
// to another template is not a spelling change, and the keys differ.
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class T> constexpr bool IsNullable = __is_pointer(T);
template <class T> constexpr bool IsOther = __is_pointer(T);
template <class T, class E = void> struct VIP {};
#ifdef B
template <class T> struct VIP<T, enable_if_t< ::N::IsOther<T> >> { using U = T; };
#else
template <class T> struct VIP<T, enable_if_t<IsNullable<T> >> { using U = T; };
#endif
}
