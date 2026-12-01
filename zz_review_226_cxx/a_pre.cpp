#include "common.h"
namespace legacy { struct OS {}; struct X {}; TagF operator<<(OS &, X); }
legacy::OS os; static_assert(same<decltype(os << legacy::X{}), TagF>::v);
