// std: c++20
#include "side.h"
// review-238b: a non-dependent qualified Function friend inside a class
// template, ::acme::h(long) vs ::acme::v1::h(long), with a later acme::h(long).
// clang 19 binds at the definition: both befriend acme::v1::h(long).
namespace acme { inline namespace v1 { int h(long); } }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::acme::v1::h(long);
#else
  friend int ::acme::h(long);
#endif
private:
  static const int p = 7;
};
}
namespace acme { int h(long); }
