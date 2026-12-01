#include "common.h"
namespace outer { TagF f(int); namespace legacy { auto u() { return f(1); } } }
static_assert(same<decltype(outer::legacy::u()), TagF>::v);
