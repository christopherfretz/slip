#include "common.h"
namespace ext { TagF f(int); }
namespace acme { using namespace ::ext; auto u() { return f(1); } }
static_assert(same<decltype(acme::u()), TagF>::v);
