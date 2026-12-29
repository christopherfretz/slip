#include "side.h"
// WP-923: the same on an object of a known class. The instance has the node of the template, and so its qualifier as written, `T` or `U`; which class that is, the arguments in the key of the instance say.
struct V { int x; ~V() { } };
extern V& v;
template <class T, class U> struct H { static void go() {
#ifdef B
  v.U::~V();
#else
  v.T::~V();
#endif
} };
void u() { H<V, V>::go(); }
