#include "side.h"
// WP-727: the instantiation's call takes the default argument of one of two declarations. The argument is dependent, so the pattern names no function.
namespace n { extern "C" int f(int, int x = 1); }
namespace m { extern "C" int f(int, int x = 2); }
template <class T> int g() {
#ifdef B
  return m::f(T());
#else
  return n::f(T());
#endif
}
int h() { return g<int>(); }
