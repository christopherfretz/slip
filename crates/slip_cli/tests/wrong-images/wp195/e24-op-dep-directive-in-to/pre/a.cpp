#include "dep/g.h"
#include "dep/a.h"
namespace legacy { constexpr bool k() { return G{1} == 1; } }
static_assert(legacy::k());
