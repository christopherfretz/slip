#ifndef WP217_SEED
#define WP217_SEED 11
#endif
int count = WP217_SEED;
#ifdef WP217_SCOPE
#define WRAP namespace hidden {
WRAP
#undef WRAP
#define WRAP }
WRAP
#endif
namespace legacy {
int seed() { return 4; }
int fixed() { return 5; }
}
#include "fallback.h"
int other() { return legacy::seed() + legacy::fixed(); }
