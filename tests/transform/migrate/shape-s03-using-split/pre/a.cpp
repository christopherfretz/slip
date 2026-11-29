#include "dep/dep.h"
struct C {
  constexpr operator legacy::A() const { return {}; }
};
namespace legacy {
struct B {};
constexpr int f(B) { return 2; }
}
namespace user {
using legacy::f;
constexpr int g() { return f(C{}); }
}
static_assert(user::g() == 1);
