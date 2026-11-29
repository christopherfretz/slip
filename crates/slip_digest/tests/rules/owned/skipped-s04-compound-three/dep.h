#if defined(DEP_WANT_Y) && defined(OWN_MAIN_X) && !defined(DEP_NEVER)
#else
#include "y.h"
#endif
namespace dep_ns { void take(int); }
