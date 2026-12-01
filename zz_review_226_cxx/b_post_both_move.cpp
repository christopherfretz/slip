#include "common.h"
namespace acme { TagF f(int); namespace a { auto u() { return f(1); } } }
static_assert(same<decltype(acme::a::u()), TagF>::v);
