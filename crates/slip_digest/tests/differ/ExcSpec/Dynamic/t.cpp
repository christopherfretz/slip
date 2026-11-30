// std: c++17
// args: -Wno-dynamic-exception-spec
#include "side.h"
// §4.5 ExcSpec `Dynamic`: throw(int) against no exception specification.
#ifdef B
void g();
#else
void g() throw(int);
#endif
