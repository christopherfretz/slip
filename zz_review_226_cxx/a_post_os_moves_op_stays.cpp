#include "common.h"
namespace legacy { struct X {}; }
namespace acme { struct OS {}; }
namespace legacy { TagF operator<<(acme::OS &, X); }
acme::OS os; static_assert(same<decltype(os << legacy::X{}), TagF>::v);
