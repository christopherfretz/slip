#include "common.h"
// rule outer::legacy -> acme ; B moves; f is outside the root
namespace acme { struct B {}; }
namespace outer { TagF f(acme::B); }
static_assert(same<decltype(f(acme::B{})), TagF>::v);
