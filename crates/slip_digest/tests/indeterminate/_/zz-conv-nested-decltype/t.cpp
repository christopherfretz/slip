#include "side.h"
// Probe - a conversion name nested in the decltype of another written target.
template<class...> using void_t = void;
struct S { operator void*(); };
template<class T> void observe(S s) {
#ifdef B
  (void)s.operator void_t<decltype(s.operator void_t<typename T::missing>*())>*();
#else
  (void)s.operator void_t<decltype(s.operator void_t<typename T::conv>*())>*();
#endif
}
