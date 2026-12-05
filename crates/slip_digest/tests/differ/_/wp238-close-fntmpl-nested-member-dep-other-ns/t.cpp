// std: c++20
#include "side.h"
// review-238b Q2b: friend member template of a class template's nested class.
namespace acme { template <class T> struct Outer { struct In { template <class U> static int m(U, T); }; }; }
namespace other { template <class T> struct Outer { struct In { template <class U> static int m(U, T); }; }; }
namespace legacy {
template <class T> struct S {
#ifdef B
  template <class U> friend int other::Outer<T>::In::m(U, T);
#else
  template <class U> friend int acme::Outer<T>::In::m(U, T);
#endif
private:
  static const int p = 1;
};
}
