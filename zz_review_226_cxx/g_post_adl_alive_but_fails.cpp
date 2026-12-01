#include "common.h"
int f;
namespace acme { struct X {}; TagF f(X); }
namespace legacy { auto u() { return f(acme::X{}); } }
