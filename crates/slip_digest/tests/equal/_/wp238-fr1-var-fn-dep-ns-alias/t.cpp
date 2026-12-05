// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent Function friend, namespace alias `alias::h(T)` vs `::acme::h(T)`.
// clang++-19: alias denotes `acme`, identical lookup per specialization -> equal.
namespace acme { int h(long); int h(double); }
namespace alias = acme;
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int alias::h(T);
#else
  friend int ::acme::h(T);
#endif
};
}
