// std: c++20
#include "side.h"
// review-238 Z7: a template declared after the class does not join either
// spelling's candidates (clang 19 keeps the definition's candidates).
namespace acme {
template <class T> struct C;
template <class U> int g(U u) { return C<U>{}.secret; }
template <class T> struct C {
#ifdef B
  friend int ::acme::g<>(T);
#else
  friend int g<>(T);
#endif
private:
  int secret = 1;
};
template <class U> int g(U *u) { return 2; }
}
int use() { int x; return acme::g<int *>(&x); }
