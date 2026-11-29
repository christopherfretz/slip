#include "dep/dep.h"
constexpr int helper() { return 1; }
namespace legacy {
constexpr int mine = 20;
}
using namespace legacy;
constexpr int g() { return dep + mine + helper(); }
static_assert(g() == 31);
