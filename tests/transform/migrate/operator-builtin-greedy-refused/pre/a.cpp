#include "dep/dep.h"
namespace legacy {
enum Bits { R = 1, W = 2 };
constexpr int g() { return R | W; }
}
static_assert(legacy::g() == 3);
