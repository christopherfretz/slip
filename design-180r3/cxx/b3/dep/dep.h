#if OWN_X
#define HDR "b.h"
#else
#define HDR "a.h"
#endif
#include HDR
#if !FEATURE
int hidden_b3;
#endif
