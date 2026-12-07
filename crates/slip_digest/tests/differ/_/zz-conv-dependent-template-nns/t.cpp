#include "side.h"
// Probe - a dependent template-id in the qualifier of the written target's argument.
template<class...> using void_t = void;
struct S { operator void*(); };
template<class T> void observe(S s) {
#ifdef B
  (void)s.operator void_t<typename T::template rebind<long>::type>*();
#else
  (void)s.operator void_t<typename T::template rebind<int>::type>*();
#endif
}
