#include "side.h"
// WP-344 (digest §3.2, §3.4; Kiln spec/ast.md §18.5): the corpus shape. A
// namespace is relocated and the partial specialisation's argument is
// requalified to the relocated variable template (`IsNullable<T>` in
// `old_ns`, `::new_ns::IsNullable<T>` in `new_ns`). The key names the
// template Kiln records, which the relocation maps: the keys are equal.
#ifdef B
namespace new_ns {
#else
namespace old_ns {
#endif
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class T> constexpr bool IsNullable = __is_pointer(T);
template <class T, class E = void> struct VIP { static bool f(const T &) { return true; } };
#ifdef B
template <class T> struct VIP<T, enable_if_t< ::new_ns::IsNullable<T> >> {
#else
template <class T> struct VIP<T, enable_if_t<IsNullable<T> >> {
#endif
  using U = T;
  static bool f(const T &t) { return t != T(nullptr); }
};
}
