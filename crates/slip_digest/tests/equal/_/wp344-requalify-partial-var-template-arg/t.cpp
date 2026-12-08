#include "side.h"
// WP-344 (digest §3.2, §3.4; Kiln spec/ast.md §18.5): a partial
// specialisation whose argument names a variable template with dependent
// arguments, written unqualified on one side and requalified on the other.
// Kiln resolves the template name at the definition and records the
// template as the entry's entity, so the key names the template and not
// the qualifier spelling: one partial specialisation, the same key.
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class T> constexpr bool IsNullable = __is_pointer(T);
template <class T, class E = void> struct VIP { static bool f(const T &) { return true; } };
#ifdef B
template <class T> struct VIP<T, enable_if_t< ::N::IsNullable<T> >> {
#else
template <class T> struct VIP<T, enable_if_t<IsNullable<T> >> {
#endif
  using U = T;
  static bool f(const T &t) { return t != T(nullptr); }
};
}
bool u(int *p) { return N::VIP<int *>::f(p); }
