// std: c++20
#include "side.h"
// review-238b Q2b: the same nested member, spelled with and without :: and
// through a namespace alias.
namespace acme { template <class T> struct Outer { struct In { static int f(T); }; }; }
namespace al = acme;
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::acme::Outer<T>::In::f(T);
#else
  friend int al::Outer<T>::In::f(T);
#endif
private:
  static const int p = 1;
};
}
