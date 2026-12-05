// std: c++26
#include "side.h"
typedef int Aligned __attribute__((aligned(16)));
#ifdef B
extern Aligned value;
#else
extern typename [: ^^Aligned :] value;
#endif
