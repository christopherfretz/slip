#include "dep/dep.h"
#define NS legacy::
namespace acme {
constexpr int mine = 2;
}
constexpr int g() { return NS dep + acme::mine; }
static_assert(g() == 9);
