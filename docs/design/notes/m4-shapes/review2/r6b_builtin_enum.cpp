// R6b's interim keeps a use whose callee is a built-in. An enum moves into acme, where a
// dependency declares an unconstrained operator template: after the move it is found (by
// unqualified lookup and by ADL) and beats the built-in `|`.
namespace acme { template <class E> constexpr E operator|(E a, E b) { return E(int(a) | int(b) | 8); } } // dependency
#ifdef POST
namespace acme { enum Bits { r = 1, w = 2 }; constexpr int g() { return r | w; } }
#else
namespace legacy { enum Bits { r = 1, w = 2 }; constexpr int g() { return r | w; } }
using legacy::g;
#endif
#ifdef POST
using acme::g;
#endif
static_assert(g() == EXPECT);
