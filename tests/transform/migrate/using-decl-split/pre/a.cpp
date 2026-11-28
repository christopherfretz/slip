#include "dep/dep.h"
namespace legacy {
struct B {};
constexpr int f(B) { return 2; }
}
namespace user {
using legacy::f;
constexpr int g() { return f(legacy::A{}) + f(legacy::B{}); }
}
static_assert(user::g() == 3);
