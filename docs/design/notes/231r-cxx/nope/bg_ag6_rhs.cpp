#include "../head.h"
template <class P1, class P2> struct G4 { G4(P2) {} };
template <class T> using GA4 = G4<void_t<typename T::Nope>, T>;
GA4 g{n::S{}};
