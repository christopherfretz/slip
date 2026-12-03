// std: c++20
#include "side.h"
// review-238b Q2b: non-dependent friend of a nested member of a class
// template specialization: acme::Outer<int>::In::f vs other::Outer<int>::In::f.
namespace acme { template <class T> struct Outer { struct In { static int f(T); }; }; }
namespace other { template <class T> struct Outer { struct In { static int f(T); }; }; }
namespace legacy {
struct C {
#ifdef B
  friend int other::Outer<int>::In::f(int);
#else
  friend int acme::Outer<int>::In::f(int);
#endif
private:
  static const int p = 1;
};
}
