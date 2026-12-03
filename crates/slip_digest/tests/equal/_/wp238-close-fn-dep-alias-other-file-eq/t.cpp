// std: c++20
#include "side.h"
// review-238b Q2a: an alias from another file naming the same namespace:
// ::ala::h(T) vs ::acme::h(T), and ala::g<> vs g<> found the same way.
#include "al.h"
namespace acme {
template <class T> struct S {
#ifdef B
  friend int ::ala::h(T);
  friend int ala::g<>(S);
#else
  friend int ::acme::h(T);
  friend int g<>(S);
#endif
private:
  static const int p = 1;
};
}
