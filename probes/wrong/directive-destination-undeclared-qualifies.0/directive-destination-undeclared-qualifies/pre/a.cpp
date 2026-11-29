#include "dep/dep.h"
using namespace legacy;
using namespace acme;
namespace acme {
constexpr int mine = 2;
}
constexpr int g() { return dep + mine; }
static_assert(g() == 3);
