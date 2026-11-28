#include "dep/dep.h"
namespace acme {
struct B {};
constexpr int f(B) { return 2; }
}
namespace user {
using legacy::f;
using acme::f;
constexpr int g() { return f(legacy::A{}) + f(acme::B{}); }
}
static_assert(user::g() == 3);
