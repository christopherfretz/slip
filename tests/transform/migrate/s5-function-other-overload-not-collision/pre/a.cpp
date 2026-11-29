#include "dep/dep.h"
namespace legacy {
constexpr int compute(int x) { return x + 1; }
}
static_assert(legacy::compute(3) == 4);
static_assert(acme::compute(1.0) == 2);
