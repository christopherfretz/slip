// std: c++20
#include "side.h"
// review-238b Q2a: DEPENDENT Function friend whose qualifier is a namespace
// alias declared in another file; only the alias's target changes
// (acme on A, other on B). clang 19: S<long> befriends acme::h(long) on A,
// other::h(long) on B.
#include "al.h"
namespace legacy {
template <class T> struct S {
  friend int ::al::h(T);
private:
  static const int p = 1;
};
}
