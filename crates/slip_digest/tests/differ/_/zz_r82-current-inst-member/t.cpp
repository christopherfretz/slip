#include "side.h"
// Probe, member variable templates of the current instantiation, unqualified,
// in a nested partial specialization of a class template.
namespace N {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool C, class T = void> using enable_if_t = typename enable_if<C, T>::type;
template <class X> struct O {
  template <class T> static constexpr bool v = __is_pointer(T);
  template <class T> static constexpr bool w = __is_pointer(T);
  template <class T, class E = void> struct I {};
#ifdef B
  template <class T> struct I<T, enable_if_t<w<T> >> { using U = T; };
#else
  template <class T> struct I<T, enable_if_t<v<T> >> { using U = T; };
#endif
};
}
