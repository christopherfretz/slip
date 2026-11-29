#include "dep/dep.h"
namespace legacy {
namespace sub {
constexpr int mine = 2;
}
}
namespace L = legacy::sub;
static_assert(legacy::sub::dep + legacy::sub::mine == 3);
