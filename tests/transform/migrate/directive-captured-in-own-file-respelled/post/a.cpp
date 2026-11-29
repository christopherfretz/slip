#include "dep/dep.h"
constexpr int helper() { return 1; }
namespace acme {
constexpr int mine = 20;
}
using namespace legacy;
using namespace acme;
constexpr int g() { return dep + mine + ::helper(); }
static_assert(g() == 31);
