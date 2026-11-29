namespace legacy {
constexpr int mine = 7;
}
#include "dep/user.h"
static_assert(ro_use() == 7);
