// std: c++20
#include "side.h"
// review-238b Q2b: friend of a member of a class template's nested class,
// dependent: acme::Outer<T>::In::f(T) vs other::Outer<T>::In::f(T).
namespace acme { template <class T> struct Outer { struct In { static int f(T); }; }; }
namespace other { template <class T> struct Outer { struct In { static int f(T); }; }; }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int other::Outer<T>::In::f(T);
#else
  friend int acme::Outer<T>::In::f(T);
#endif
private:
  static const int p = 1;
};
}
