#include "side.h"

constexpr int f(int n) { return n; }
struct Base { static constexpr int n = 1; };
struct Empty {};
template<class T> struct P;
template<class T> struct P<T*> : Base, T {
#ifdef B
  template<class U> static int call() requires (::f(P<T*>::n) > 0) { return 1; }
#else
  template<class U> static int call() requires (f(P<T*>::n) > 0) { return 1; }
#endif
};
template int P<Empty*>::call<int>();
