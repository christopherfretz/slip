#include "side.h"
// §4.5 FuncProto `abis`: swift_context parameter ABI against ordinary.
#ifdef B
__attribute__((swiftcall)) void f(void **a, void **c);
#else
__attribute__((swiftcall)) void f(void **a, void **c __attribute__((swift_context)));
#endif
