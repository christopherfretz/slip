// std: c++20
#include "side.h"
// WP-238 (FD-1): namespace prefix on a nested dependent class qualifier is spelling.
namespace acme {
template <class T> struct Outer { struct Inner { static void f(); }; };
template <class T> struct S {
#ifdef B
  friend void ::acme::Outer<T>::Inner::f();
#else
  friend void Outer<T>::Inner::f();
#endif
};
}
