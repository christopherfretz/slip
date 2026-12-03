// std: c++20
#include "side.h"
// review-238b Q2b: the nested member through an alias template (transparent;
// g++-14 accepts both; clang 19 ignores both friends). Over-refusal pin, pre-existing.
namespace acme { template <class T> struct Outer { struct In { static int f(T); }; }; }
namespace legacy {
template <class T> using OA = acme::Outer<T>;
template <class T> struct S {
#ifdef B
  friend int OA<T>::In::f(T);
#else
  friend int acme::Outer<T>::In::f(T);
#endif
private:
  static const int p = 1;
};
}
