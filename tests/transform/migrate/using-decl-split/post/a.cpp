#include "dep/dep.h"
namespace acme {
struct B {};
constexpr int f(B) { return 2; }
}
struct C1 {
  constexpr operator legacy::A() const { return {}; }
};
struct C2 {
  constexpr operator acme::B() const { return {}; }
};
namespace user {
constexpr int g() {
  using legacy::f;
  using acme::f;
  return f(C1{}) + f(C2{});
}
}
static_assert(user::g() == 3);
