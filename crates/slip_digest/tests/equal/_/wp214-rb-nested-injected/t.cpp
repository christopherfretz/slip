#include "side.h"
// O inside O<T>::I<U> is the enclosing class's injected-class-name O<T> (the base O<U> is dependent and not searched)
template<class T> struct O { int w=0; O(){} O(int v){w=v;}
  template<class U> struct I : O<U> {
#ifdef B
  I() : O<T>(1) {}
#else
  I() : O(1) {}
#endif
}; };
O<int>::I<int> s;
