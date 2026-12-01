#include "common.h"
namespace ext { TagF f(int); }
namespace legacy { using namespace ::ext; auto u() { return f(1); } }
static_assert(same<decltype(legacy::u()), TagF>::v);
