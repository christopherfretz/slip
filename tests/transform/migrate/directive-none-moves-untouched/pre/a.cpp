#include "dep/dep.h"
namespace legacy {
constexpr int mine = 2;
}
using namespace legacy;
constexpr int g() { return dep; }
static_assert(g() == 1);
static_assert(legacy::mine == 2);
