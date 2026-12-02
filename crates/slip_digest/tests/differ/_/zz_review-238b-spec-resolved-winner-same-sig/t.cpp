// std: c++20
#include "side.h"
// review-238b Q3: resolved Specialization friend; B adds a more constrained
// template of the same signature, which wins: the target is acme::g<acme::C>
// on both sides by name, but a different template's specialization.
namespace acme {
template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
#ifdef B
template <class U> requires true constexpr int g(U u) { if constexpr (requires { u.p; }) return 5; else return 2; }
#endif
struct C {
  friend constexpr int g<>(C);
private:
  int p = 1;
};
}
