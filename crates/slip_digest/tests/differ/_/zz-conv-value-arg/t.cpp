#include "side.h"
// Probe - a value template argument of the written conversion target.
template<decltype(sizeof 0)> using void_v = void;
struct S { operator void*(); };
template<class T> void observe(S s) {
#ifdef B
  (void)s.operator void_v<sizeof(typename T::missing)>*();
#else
  (void)s.operator void_v<sizeof(typename T::conv)>*();
#endif
}
