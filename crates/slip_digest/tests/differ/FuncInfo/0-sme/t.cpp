// target: aarch64-unknown-linux-gnu
#include "side.h"
// §4.5 FuncInfo `0-sme`: __arm_streaming against plain on AArch64.
#ifdef B
void (*v)();
#else
void (*v)() __arm_streaming;
#endif
