#include "side.h"
// Probe - a qualified conversion name on a dependent receiver.
template<class...> using void_t = void;
struct S { operator void*(); };
template<class T> void observe(T t) {
#ifdef B
  (void)t.S::operator void_t<typename T::missing>*();
#else
  (void)t.S::operator void_t<typename T::conv>*();
#endif
}
