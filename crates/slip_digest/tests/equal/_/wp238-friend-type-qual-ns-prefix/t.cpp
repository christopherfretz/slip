// std: c++20
#include "side.h"
// WP-238 (FD-1): namespace prefix on a type-component qualifier is spelling, while the type component stays.
namespace acme {
template <class T> struct Bq { static void f(); };
template <class T> struct S {
#ifdef B
  friend void ::acme::Bq<T>::f();
#else
  friend void Bq<T>::f();
#endif
};
}
