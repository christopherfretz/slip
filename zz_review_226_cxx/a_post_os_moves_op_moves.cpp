#include "common.h"
namespace legacy { struct X {}; }
namespace acme { struct OS {}; TagF operator<<(OS &, legacy::X); }
acme::OS os; static_assert(same<decltype(os << legacy::X{}), TagF>::v);
