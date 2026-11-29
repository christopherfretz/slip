namespace legacy {
constexpr int mine = 4;
}
#include "dep/ro.h"
static_assert(ro_use() == 4);
