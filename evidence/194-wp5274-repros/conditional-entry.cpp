#ifdef BASE_ENTRY
#include "conditional-entry.h"
#endif
#ifdef USE_BACKTRACE
namespace earlier {
#include BACKTRACE_HEADER
}
#endif
