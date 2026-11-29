#include "dep/dep.h"
namespace acme {
enum Bits { R = 1, W = 2 };
constexpr int g() { return R | W; }
}
static_assert(acme::g() == 3);
