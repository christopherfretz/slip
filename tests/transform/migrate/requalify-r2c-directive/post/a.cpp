#include "dep/dep.h"
namespace acme {
constexpr int mine = 2;
}
using namespace legacy;
constexpr int g() { return dep; }
static_assert(g() == 5);
static_assert(acme::mine == 2);
