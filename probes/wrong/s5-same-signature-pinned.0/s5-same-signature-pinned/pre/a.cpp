#include "dep/dep.h"
namespace acme {
constexpr int compute(int x) { return x + 1; }
constexpr int other() { return 5; }
}
static_assert(acme::compute(3) == 4);
static_assert(acme::other() == 5);
static_assert(acme::compute(3) == 103);
