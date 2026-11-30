// std: c++17
// args: -Wno-dynamic-exception-spec
#include "side.h"
// §4.5 ExcSpec `Dynamic.0`: throw(int) against throw(long).
#ifdef B
void g() throw(long);
#else
void g() throw(int);
#endif
