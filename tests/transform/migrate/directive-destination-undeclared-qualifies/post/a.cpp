#include "dep/dep.h"
using namespace legacy;
namespace acme {
constexpr int mine = 2;
}
constexpr int g() { return dep + acme::mine; }
static_assert(g() == 3);
