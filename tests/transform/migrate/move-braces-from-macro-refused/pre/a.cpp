#include "dep/ns.h"
DEP_BEGIN_NS
constexpr int mover() { return 1; }
DEP_END_NS
static_assert(legacy::mover() == 1);
