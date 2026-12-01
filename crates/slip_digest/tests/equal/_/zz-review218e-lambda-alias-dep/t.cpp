#include "side.h"
// std: c++20
// re-check e probe: Kiln WP-3860 (pin 49015a109) accepts these; a lambda in an
// alias template used with dependent arguments has a dependent closure type.
template <bool V, class T> struct A { static constexpr bool value = V; };
template <class T> using AT = A<[] { return sizeof(T) != sizeof(T *); }(), T>;
template <class T> struct BB { using type = T; };
template <class T> void f() {
  static_assert(BB<AT<T>>::type::value);
  static_assert(!BB<AT<T *>>::type::value);
}
template void f<char>();
template <class T> using HasType = A<[] {
  if constexpr (requires { typename T::type; }) return true; else return false;
}(), T>;
template <class T> constexpr bool has_type() { return HasType<T>::value; }
struct WithType { using type = int; };
static_assert(has_type<WithType>());
template <class T> struct C { using X = AT<T>; static constexpr bool v = X::value; };
static_assert(C<char>::v);
