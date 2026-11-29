#include "dep/dep.h"
namespace acme {
constexpr int mine = 2;
}
using namespace legacy;
using namespace acme;
constexpr int g() { return dep + mine; }
static_assert(g() == 3);
