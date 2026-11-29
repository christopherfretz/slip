#include "dep/dep.h"
using namespace legacy;
namespace legacy {
constexpr int mine = 2;
}
constexpr int g() { return dep + mine; }
static_assert(g() == 3);
