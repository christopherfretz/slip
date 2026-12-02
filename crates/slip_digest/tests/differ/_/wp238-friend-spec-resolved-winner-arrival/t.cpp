// std: c++20
#include "side.h"
// WP-238 FR1 (N1): on the resolved Specialization path (non-template struct C),
// found is not written (232r §2.3 ruling), and an arrival that changes the
// winning specialization still differs because the resolved target entity changes.
// clang++-19 -std=c++20: side A befriends g<Box<C>> (returns 1),
// side B befriends more-specialized g<C>(Box<C>) (returns 5).
namespace acme {
template <class T> struct Box { T v; };
#ifdef B
template <class U> constexpr int g(Box<U> b) { if constexpr (requires { b.v.p; }) return 5; else return 2; }
#endif
template <class U> constexpr int g(U b) { if constexpr (requires { b.v.p; }) return 1; else return 3; }
struct C {
  friend constexpr int g<>(Box<C>);
private:
  int p = 1;
};
}
int run() { return acme::g(acme::Box<acme::C>{acme::C{}}); }
