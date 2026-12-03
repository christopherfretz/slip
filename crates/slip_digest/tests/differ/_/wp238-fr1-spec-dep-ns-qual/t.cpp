// std: c++20
#include "side.h"
// review-238 Z3: DEPENDENT Specialization friend, qualifier names a
// different namespace with a same-shaped template.
namespace acme { template <class U> int g(U); }
namespace other { template <class U> int g(U); }
namespace legacy {
template <class T> struct S {
#ifdef B
  friend int ::other::g<>(S);
#else
  friend int ::acme::g<>(S);
#endif
};
}
