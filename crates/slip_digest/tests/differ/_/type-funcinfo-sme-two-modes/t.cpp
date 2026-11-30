// target: aarch64-unknown-linux-gnu
#include "side.h"
// §4.5 FuncInfo `0-sme`: __arm_streaming against __arm_streaming_compatible.
#ifdef B
void (*v)() __arm_streaming_compatible;
#else
void (*v)() __arm_streaming;
#endif
