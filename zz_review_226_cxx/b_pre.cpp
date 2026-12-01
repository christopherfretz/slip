#include "common.h"
namespace legacy { TagF f(int); namespace a { auto u() { return f(1); } } }
static_assert(same<decltype(legacy::a::u()), TagF>::v);
