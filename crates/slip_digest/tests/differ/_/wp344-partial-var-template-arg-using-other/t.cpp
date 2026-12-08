#include "side.h"
// WP-344 (digest §3.2, §3.4): one spelling, two templates. The unqualified
// `V<T>` names `P::V` on one side and `Q::V` on the other (through a
// using-declaration, Kiln spec/ast.md §18.5): the partial specialisations
// are different entities, and their keys differ though the spelling and
// Kiln's profile of the argument are the same.
namespace P { template <class T> constexpr bool V = __is_pointer(T); }
namespace Q { template <class T> constexpr bool V = __is_pointer(T); }
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
#ifdef B
using Q::V;
#else
using P::V;
#endif
template <class T, class E = void> struct VIP {};
template <class T> struct VIP<T, enable_if_t<V<T> >> { using U = T; };
}
