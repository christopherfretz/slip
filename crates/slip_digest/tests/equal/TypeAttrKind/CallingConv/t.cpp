#include "side.h"
// §4.3 TypeAttrKind `CallingConv`: default calling convention is Attributed sugar.
#ifdef B
void (*v)();
#else
void (__attribute__((cdecl)) *v)();
#endif
