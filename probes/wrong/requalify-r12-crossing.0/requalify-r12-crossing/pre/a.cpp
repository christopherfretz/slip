#include "dep/dep.h"
#define NS acme::
namespace acme {
constexpr int mine = 1;
}
constexpr int g() { return NS mine + NS dep; }
static_assert(g() == 3);
