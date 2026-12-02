// std: c++20
#include "side.h"
// review-238 Z5: in a class template, a qualified friend of a non-template
// overload (`::acme::f(T)`) vs a qualified template-id (`::acme::f<>(T)`).
namespace acme { int f(int); template <class U> int f(U); }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::acme::f<>(T);
#else
  friend int ::acme::f(T);
#endif
};
}
