namespace legacy {
constexpr int mine = 5;
}
#include "dep/macro.h"
constexpr int g() { return USE_MINE(); }
static_assert(g() == 5);
