#include "common.h"
namespace legacy { namespace d { TagF f(int); } using namespace d; auto u() { return f(1); } }
static_assert(same<decltype(legacy::u()), TagF>::v);
