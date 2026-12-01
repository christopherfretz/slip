#include "common.h"
namespace acme { struct OS {}; struct X {}; }
namespace legacy { TagF operator<<(acme::OS &, acme::X); }
acme::OS os; static_assert(same<decltype(os << acme::X{}), TagF>::v);
