#include "dep/api.h"
namespace legacy {
constexpr int dep_hook(int x) { return x + 1; }
constexpr int mine(int x) { return x + 2; }
}
static_assert(legacy::dep_hook(1) == 2);
static_assert(legacy::mine(1) == 3);
