// std: c++20
#include "side.h"
// review-238b Q2a: Specialization friend (dependent and not) through a
// namespace alias declared in another file whose target changes by side.
// clang 19: befriends acme::g<..> on A, other::g<..> on B.
#include "al.h"
namespace legacy {
template <class T> struct S {
  friend int ::al::g<>(S);
private:
  static const int p = 1;
};
struct C {
  friend int al::g<>(C);
private:
  static const int p = 1;
};
}
