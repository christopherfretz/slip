// std: c++20
#include "side.h"
// review-238b Q3: resolved Specialization friend over an overload set that
// using-declarations bring into acme from two namespaces; on B the second,
// more constrained one arrives and wins.
namespace a { template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; } }
namespace b { template <class U> requires true constexpr int g(U u) { if constexpr (requires { u.p; }) return 5; else return 2; } }
namespace acme {
using a::g;
#ifdef B
using b::g;
#endif
struct C {
  friend constexpr int g<>(C);
private:
  int p = 1;
};
}
