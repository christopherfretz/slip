// std: c++20
#include "side.h"
// review-238b Q2a: DEPENDENT Function friend through two aliases declared in
// another file: ::ala::h(T) (acme) vs ::alo::h(T) (other).
#include "al.h"
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::alo::h(T);
#else
  friend int ::ala::h(T);
#endif
private:
  static const int p = 1;
};
}
