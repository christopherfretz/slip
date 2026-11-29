#define DEP_FEAT OWN_FEATURE
#if DEP_FEAT
#define DEP_A 1
#endif
#ifdef DEP_A
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include "y.h"
#endif
namespace dep_ns { void take(int); }
