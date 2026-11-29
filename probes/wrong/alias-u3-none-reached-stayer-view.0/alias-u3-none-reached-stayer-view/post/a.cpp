#include "dep/dep.h"
namespace acme {
namespace sub {
constexpr int mine = 2;
}
}
namespace L = acme::sub;
static_assert(legacy::sub::dep + acme::sub::mine == 3);
