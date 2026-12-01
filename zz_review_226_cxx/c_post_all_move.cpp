#include "common.h"
namespace acme { namespace d { TagF f(int); } using namespace d; auto u() { return f(1); } }
static_assert(same<decltype(acme::u()), TagF>::v);
