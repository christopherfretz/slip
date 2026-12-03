#include "dep/g.h"
#include "dep/a.h"
namespace acme { constexpr bool k() { return G{1} == 1; } }
static_assert(acme::k());
