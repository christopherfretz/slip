#include "common.h"
int f;
namespace legacy { struct X {}; TagF f(X); auto u() { return f(X{}); } }
static_assert(same<decltype(legacy::u()), TagF>::v);
