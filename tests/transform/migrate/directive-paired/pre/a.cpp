#include "dep/dep.h"
namespace legacy {
constexpr int mine = 2;
}
using namespace legacy;
constexpr int g() { return dep + mine; }
static_assert(g() == 3);
