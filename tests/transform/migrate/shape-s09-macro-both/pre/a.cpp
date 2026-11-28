#include "qual.h"
#include "dep/dep.h"
namespace legacy {
constexpr int mine = 2;
}
constexpr int owned_user() { return QUAL(mine); }
static_assert(ro_user() + owned_user() == 3);
