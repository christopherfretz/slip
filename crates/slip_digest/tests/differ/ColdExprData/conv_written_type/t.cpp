#include "side.h"

template<class...> using void_t = void;
struct S { operator void*(); };

// The selected conversion is to void* in both versions. Instantiation
// still needs T::conv (or T::missing) to form the written template argument.
template<class T> void observe(S s) {
#ifdef B
  (void)s.operator void_t<typename T::missing>*();
#else
  (void)s.operator void_t<typename T::conv>*();
#endif
}
