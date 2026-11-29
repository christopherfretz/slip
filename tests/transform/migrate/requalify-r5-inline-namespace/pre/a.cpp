#include "dep/dep.h"
constexpr int helper() { return 1; }
namespace legacy {
constexpr int g() { return helper(); }
}
static_assert(legacy::g() == 1);
